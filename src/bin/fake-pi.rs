//! Fake Pi: speaks the RPC protocol of `pi --mode rpc` and replays a script, for tests.
//!
//! `FAKE_PI_SCRIPT` names a JSON file: an array of runs, one consumed per prompt or follow-up,
//! each an array of actions: `{"bash": "<shell command>"}`, `{"say": "<text>"}`, or `{"error": "<errorMessage>"}`, an assistant message the provider
//! failed, as Pi ends one once its retries are spent (and still settles cleanly after).
//! With `--session <file>` (a Chat Run) the script is ignored: each prompt is appended to that file, as Pi's session would be,
//! and answered by running the text after `$ ` as a shell command (then saying "done"), or else by saying `you said: <text>`.
//! A message `ask <choice|text|confirm> <question>[ | <option>]...` makes it call `ask_operator`, as a Chat Run's Pi can: it
//! raises the `extension_ui_request` the real Pi does (select, input or confirm; docs/rpc-extension-ui.md), waits for the matching
//! `extension_ui_response`, then says `got: <answer>` (`yes`/`no` for a confirm, nothing for a dismissed dialog).
//! A message `memory <text>` makes it call `memory`, as a Chat Run's Pi can: it raises the `editor` request the extension does (titled
//! `ferro:memory`, the text as its prefill), waits for the response, and the tool's result is `Memory saved.` for the answer `ok`, else
//! the answer itself as a tool error; then it says `got: <result>`.
//! A message starting `deaf ` (then any of the above) makes this Pi ignore `abort` from then on, as a hung Pi would.
//! A Task Run whose prompt is `subagent` (not a script action) makes one `subagent` call, whose result is a real Pi's (tests/fixtures/subagent-tool-execution-end.json),
//! with child usage of 45 tokens and cost 0.03, as the `subagent` extension reports it (ticket 95).
//! Every assistant message reports fixed usage (15 tokens, cost 0.001).
//! Builds its records by hand, not from `ferromancer::pi`, so the client is tested against it.

use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::VecDeque, future::Future, io::Write, pin::Pin, process::Stdio, rc::Rc};
use tokio::{io::{AsyncBufReadExt, BufReader}, process::Command, sync::{mpsc, Mutex}};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Bash(String),
    Say(String),
    /// kind, question, options
    Ask(String, String, Vec<String>),
    /// the new memory
    Memory(String),
    Subagent,
    Error(String),
}

/// The `extension_ui_response`s Pi has read from stdin, for the run that is waiting for one.
type Responses = Rc<Mutex<mpsc::UnboundedReceiver<Value>>>;

static ASKED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

fn out(record: Value) {
    println!("{record}");
}

fn usage() -> Value {
    json!({"input":10,"output":5,"cacheRead":0,"cacheWrite":0,"totalTokens":15,
           "cost":{"input":0.0005,"output":0.0005,"cacheRead":0.0,"cacheWrite":0.0,"total":0.001}})
}

/// One assistant message: start, one content update (text: one per word), end.
fn assistant(block: Value, stop: &str) {
    let msg = |stop: &str, content: Value| json!({"role":"assistant","content":content,"stopReason":stop,"usage":usage()});
    out(json!({"type":"message_start","message":msg("pending", json!([]))}));
    let events = match block["text"].as_str() {
        Some(text) => text.split_inclusive(' ').map(|word| json!({"type":"text_delta","contentIndex":0,"delta":word})).collect(),
        None => vec![json!({"type":"toolcall_end","contentIndex":0,"toolCall":block})],
    };
    for event in events {
        out(json!({"type":"message_update","usage":usage(),"assistantMessageEvent":event}));
    }
    out(json!({"type":"message_end","message":msg(stop, json!([block]))}));
}

/// Raises an `extension_ui_request` (given without its `id` and `type`) and waits for the response to it.
async fn dialog(responses: &Responses, mut request: Value) -> Value {
    let ui_id = format!("ui-{}", ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed)); // Pi uses a uuid: unique within a Run
    (request["type"], request["id"]) = ("extension_ui_request".into(), ui_id.clone().into());
    out(request);
    loop {
        let r = responses.lock().await.recv().await.expect("stdin open");
        if r["id"] == ui_id { return r }
    }
}

/// Combined output of a shell command and whether it failed.
async fn shell(cmd: &str) -> (String, bool) {
    // kill_on_drop: an abort drops this future, which kills the shell.
    match Command::new("sh").args(["-c", cmd]).stdin(Stdio::null()).kill_on_drop(true).output().await {
        Ok(o) => (format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)), !o.status.success()),
        Err(e) => (e.to_string(), true),
    }
}

async fn play(prompt: String, actions: Vec<Action>, responses: Responses) {
    out(json!({"type":"agent_start"}));
    let user = json!({"role":"user","content":prompt});
    out(json!({"type":"message_start","message":user}));
    out(json!({"type":"message_end","message":user}));
    for (i, action) in actions.into_iter().enumerate() {
        out(json!({"type":"turn_start"}));
        match action {
            Action::Say(text) => assistant(json!({"type":"text","text":text}), "stop"),
            Action::Error(e) => {
                out(json!({"type":"message_start","message":{"role":"assistant","content":[],"stopReason":"pending"}}));
                out(json!({"type":"message_end","message":{"role":"assistant","content":[],"stopReason":"error","errorMessage":e,"usage":usage()}}));
            }
            Action::Bash(cmd) => {
                let id = format!("call_{i}");
                let args = json!({"command":cmd});
                assistant(json!({"type":"toolCall","id":id,"name":"bash","arguments":args}), "toolUse");
                out(json!({"type":"tool_execution_start","toolCallId":id,"toolName":"bash","args":args}));
                let (text, is_error) = shell(&cmd).await;
                let result = json!({"content":[{"type":"text","text":text}],"details":{}});
                out(json!({"type":"tool_execution_end","toolCallId":id,"toolName":"bash","result":result,"isError":is_error}));
            }
            Action::Subagent => {
                // The sample's own tool call id is kept: it is the shape that matters, and nothing reads the id.
                let mut end: Value = serde_json::from_str(include_str!("../../tests/fixtures/subagent-tool-execution-end.json")).expect("sample");
                let (id, args) = (format!("call_{i}"), end["result"]["details"]["results"][0]["task"].clone());
                end["toolCallId"] = id.clone().into();
                assistant(json!({"type":"toolCall","id":id,"name":"subagent","arguments":{"task":args}}), "toolUse");
                out(json!({"type":"tool_execution_start","toolCallId":id,"toolName":"subagent","args":{"task":args}}));
                out(end);
            }
            Action::Ask(kind, question, options) => {
                let id = format!("call_{i}");
                let args = json!({"question":question,"kind":kind,"options":options});
                assistant(json!({"type":"toolCall","id":id,"name":"ask_operator","arguments":args}), "toolUse");
                out(json!({"type":"tool_execution_start","toolCallId":id,"toolName":"ask_operator","args":args}));
                let response = dialog(&responses, match kind.as_str() {
                    "choice" => json!({"method":"select","title":question,"options":options}),
                    "text" => json!({"method":"input","title":question}),
                    _ => json!({"method":"confirm","title":question,"message":""}),
                }).await;
                let answer = match (&response["value"], &response["confirmed"]) {
                    (Value::String(v), _) => v.clone(),
                    (_, Value::Bool(b)) => (if *b { "yes" } else { "no" }).into(),
                    _ => String::new(),
                };
                let result = json!({"content":[{"type":"text","text":answer}],"details":{}});
                out(json!({"type":"tool_execution_end","toolCallId":id,"toolName":"ask_operator","result":result,"isError":false}));
                out(json!({"type":"turn_end","toolResults":[]}));
                out(json!({"type":"turn_start"}));
                assistant(json!({"type":"text","text":format!("got: {answer}")}), "stop");
            }
            Action::Memory(content) => {
                let id = format!("call_{i}");
                let args = json!({"content":content});
                assistant(json!({"type":"toolCall","id":id,"name":"memory","arguments":args}), "toolUse");
                out(json!({"type":"tool_execution_start","toolCallId":id,"toolName":"memory","args":args}));
                let response = dialog(&responses, json!({"method":"editor","title":"ferro:memory","prefill":content})).await;
                let (text, is_error) = match response["value"].as_str() {
                    Some("ok") => ("Memory saved.".to_string(), false),
                    Some(why) => (why.to_string(), true),
                    None => ("The memory was not saved.".to_string(), true),
                };
                let result = json!({"content":[{"type":"text","text":text}],"details":{}});
                out(json!({"type":"tool_execution_end","toolCallId":id,"toolName":"memory","result":result,"isError":is_error}));
                out(json!({"type":"turn_end","toolResults":[]}));
                out(json!({"type":"turn_start"}));
                assistant(json!({"type":"text","text":format!("got: {text}")}), "stop");
            }
        }
        out(json!({"type":"turn_end","toolResults":[]}));
    }
    out(json!({"type":"agent_end","messages":[],"willRetry":false}));
}

#[tokio::main]
async fn main() {
    let mut script: VecDeque<Vec<Action>> = std::env::var("FAKE_PI_SCRIPT")
        .ok()
        .map(|p| serde_json::from_slice(&std::fs::read(p).expect("read FAKE_PI_SCRIPT")).expect("parse FAKE_PI_SCRIPT"))
        .unwrap_or_default();
    let session = std::env::args().skip_while(|a| a != "--session").nth(1);
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut pending: VecDeque<String> = VecDeque::new(); // prompts and follow-ups not yet played
    let mut run: Option<Pin<Box<dyn Future<Output = ()>>>> = None;
    let mut busy = false; // from an accepted prompt until agent_settled
    let mut aborted = false;
    let mut deaf = false; // ignores abort
    let (responses_tx, responses) = mpsc::unbounded_channel();
    let responses: Responses = Rc::new(Mutex::new(responses));

    loop {
        if run.is_none() {
            if let Some(mut message) = pending.pop_front() {
                if let Some(rest) = message.strip_prefix("deaf ") {
                    (deaf, message) = (true, rest.into());
                }
                let actions = match &session {
                    Some(path) => {
                        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("open --session file");
                        writeln!(file, "{}", json!({"type":"message","role":"user","content":message})).expect("write --session file");
                        if let Some(cmd) = message.strip_prefix("$ ") {
                            vec![Action::Bash(cmd.into()), Action::Say("done".into())]
                        } else if let Some(content) = message.strip_prefix("memory ") {
                            vec![Action::Memory(content.into())]
                        } else if let Some((kind, rest)) = message.strip_prefix("ask ").and_then(|a| a.split_once(' ')) {
                            let mut parts = rest.split(" | ").map(String::from);
                            vec![Action::Ask(kind.into(), parts.next().unwrap_or_default(), parts.collect())]
                        } else {
                            vec![Action::Say(format!("you said: {message}"))]
                        }
                    }
                    None if message == "subagent" => vec![Action::Subagent],
                    None => script.pop_front().unwrap_or_default(),
                };
                run = Some(Box::pin(play(message, actions, responses.clone())));
            } else if busy {
                out(json!({"type":"agent_settled","aborted":aborted}));
                (busy, aborted) = (false, false);
            }
        }
        tokio::select! {
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { return }; // stdin closed: orderly shutdown
                let Ok(cmd) = serde_json::from_str::<Value>(&line) else {
                    out(json!({"type":"response","command":"parse","success":false,"error":"Failed to parse command"}));
                    continue;
                };
                let (id, kind, message) = (&cmd["id"], cmd["type"].as_str().unwrap_or(""), cmd["message"].as_str().unwrap_or(""));
                let reply = |success: bool, data: Value, error: &str| {
                    let mut r = json!({"type":"response","command":kind,"success":success});
                    if !id.is_null() { r["id"] = id.clone(); }
                    if success { r["data"] = data } else { r["error"] = error.into() }
                    out(r);
                };
                match kind {
                    "extension_ui_response" => drop(responses_tx.send(cmd.clone())), // no reply, as in Pi
                    "prompt" if busy && cmd["streamingBehavior"].is_null() =>
                        reply(false, Value::Null, "Agent is already processing. Specify streamingBehavior ('steer' or 'followUp') to queue the message."),
                    "prompt" | "follow_up" => {
                        let started = !busy;
                        pending.push_back(message.into());
                        busy = true;
                        reply(true, json!({"disposition": if started { "started" } else { "queued" }}), "");
                    }
                    "abort" => {
                        if !deaf && run.take().is_some() {
                            out(json!({"type":"agent_end","messages":[],"willRetry":false}));
                            (pending.clear(), aborted = true);
                        }
                        reply(true, Value::Null, "");
                    }
                    other => reply(false, Value::Null, &format!("Unknown command: {other}")),
                }
            }
            _ = async { run.as_mut().unwrap().await }, if run.is_some() => run = None,
        }
    }
}
