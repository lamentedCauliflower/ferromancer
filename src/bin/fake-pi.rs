//! Fake Pi: speaks the RPC protocol of `pi --mode rpc` and replays a script, for tests.
//!
//! `FAKE_PI_SCRIPT` names a JSON file: an array of runs, one consumed per prompt or follow-up,
//! each an array of actions: `{"bash": "<shell command>"}` or `{"say": "<text>"}`.
//! With `--session <file>` (a Chat Run) the script is ignored: each prompt is appended to that file, as Pi's session would be,
//! and answered by running the text after `$ ` as a shell command (then saying "done"), or else by saying `you said: <text>`.
//! Every assistant message reports fixed usage (15 tokens, cost 0.001).
//! Builds its records by hand, not from `ferromancer::pi`, so the client is tested against it.

use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::VecDeque, future::Future, io::Write, pin::Pin, process::Stdio};
use tokio::{io::{AsyncBufReadExt, BufReader}, process::Command};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Bash(String),
    Say(String),
}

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

/// Combined output of a shell command and whether it failed.
async fn shell(cmd: &str) -> (String, bool) {
    // kill_on_drop: an abort drops this future, which kills the shell.
    match Command::new("sh").args(["-c", cmd]).stdin(Stdio::null()).kill_on_drop(true).output().await {
        Ok(o) => (format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)), !o.status.success()),
        Err(e) => (e.to_string(), true),
    }
}

async fn play(prompt: String, actions: Vec<Action>) {
    out(json!({"type":"agent_start"}));
    let user = json!({"role":"user","content":prompt});
    out(json!({"type":"message_start","message":user}));
    out(json!({"type":"message_end","message":user}));
    for (i, action) in actions.into_iter().enumerate() {
        out(json!({"type":"turn_start"}));
        match action {
            Action::Say(text) => assistant(json!({"type":"text","text":text}), "stop"),
            Action::Bash(cmd) => {
                let id = format!("call_{i}");
                let args = json!({"command":cmd});
                assistant(json!({"type":"toolCall","id":id,"name":"bash","arguments":args}), "toolUse");
                out(json!({"type":"tool_execution_start","toolCallId":id,"toolName":"bash","args":args}));
                let (text, is_error) = shell(&cmd).await;
                let result = json!({"content":[{"type":"text","text":text}],"details":{}});
                out(json!({"type":"tool_execution_end","toolCallId":id,"toolName":"bash","result":result,"isError":is_error}));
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

    loop {
        if run.is_none() {
            if let Some(message) = pending.pop_front() {
                let actions = match &session {
                    Some(path) => {
                        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("open --session file");
                        writeln!(file, "{}", json!({"type":"message","role":"user","content":message})).expect("write --session file");
                        match message.strip_prefix("$ ") {
                            Some(cmd) => vec![Action::Bash(cmd.into()), Action::Say("done".into())],
                            None => vec![Action::Say(format!("you said: {message}"))],
                        }
                    }
                    None => script.pop_front().unwrap_or_default(),
                };
                run = Some(Box::pin(play(message, actions)));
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
                    "prompt" if busy && cmd["streamingBehavior"].is_null() =>
                        reply(false, Value::Null, "Agent is already processing. Specify streamingBehavior ('steer' or 'followUp') to queue the message."),
                    "prompt" | "follow_up" => {
                        let started = !busy;
                        pending.push_back(message.into());
                        busy = true;
                        reply(true, json!({"disposition": if started { "started" } else { "queued" }}), "");
                    }
                    "abort" => {
                        if run.take().is_some() {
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
