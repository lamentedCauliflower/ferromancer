use ferromancer::pi::{Client, Record};
use std::{io::Write, time::Duration};
use tokio::time::timeout;

/// A file in the temp dir, named for this process, removed when the test ends, passed or failed: these tests used to leave
/// seven `fake-pi-*` files in `/tmp` on every `cargo test`.
struct Tmp(std::path::PathBuf);

impl Tmp {
    fn new(name: &str) -> Self {
        Tmp(std::env::temp_dir().join(format!("fake-pi-{}-{name}", std::process::id())))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl std::ops::Deref for Tmp {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

/// Spawns the fake Pi with `script`, returning the client and the script's file, which lives as long as the test keeps it.
fn fake(name: &str, script: &str) -> (Client, Tmp) {
    let path = Tmp::new(&format!("{name}.json"));
    std::fs::write(&*path, script).unwrap();
    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_fake-pi"));
    cmd.args(["--mode", "rpc", "--no-session"]).env("FAKE_PI_SCRIPT", &*path);
    (Client::spawn(cmd).unwrap(), path)
}

#[tokio::test]
async fn scripted_run_and_follow_up_land_in_a_session_file() {
    let (mut pi, _script) = fake("run", r#"[
        [{"bash":"sleep 0.2; echo hello"}, {"bash":"echo oops >&2; exit 3"}, {"say":"done"}],
        [{"bash":"echo again"}]
    ]"#);
    let session = Tmp::new("session.jsonl");
    let mut file = std::fs::File::create(&*session).unwrap();

    pi.prompt("do it").await.unwrap();
    pi.follow_up("and again").await.unwrap();
    let aborted = timeout(Duration::from_secs(20), pi.settled(|line| writeln!(file, "{line}").unwrap()))
        .await
        .expect("settled in time")
        .unwrap();
    assert!(!aborted);

    // Read the session file back through the client's own types.
    let records: Vec<Record> = std::fs::read_to_string(&*session)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let tool_results: Vec<(String, bool)> = records
        .iter()
        .filter_map(|r| match r {
            Record::ToolExecutionEnd { result, is_error, .. } => Some((result["content"][0]["text"].as_str().unwrap().into(), *is_error)),
            _ => None,
        })
        .collect();
    assert_eq!(tool_results, [("hello\n".into(), false), ("oops\n".into(), true), ("again\n".into(), false)]);
    assert_eq!(records.iter().filter(|r| matches!(r, Record::ToolExecutionStart { tool_name, .. } if tool_name == "bash")).count(), 3);
    assert_eq!(records.iter().filter(|r| matches!(r, Record::AgentStart)).count(), 2, "follow-up is a second run");
    let cost: f64 = records.iter().map(|r| if let Record::MessageUpdate { usage, .. } = r { usage.cost.total } else { 0.0 }).sum();
    assert!((cost - 0.004).abs() < 1e-9, "four assistant messages at 0.001, got {cost}");
    assert!(matches!(records.last(), Some(Record::AgentSettled { aborted: false })), "settled is last");
    assert_eq!(records.iter().filter(|r| matches!(r, Record::AgentSettled { .. })).count(), 1);
}

#[tokio::test]
async fn abort_settles_as_aborted() {
    let (mut pi, _script) = fake("abort", r#"[[{"bash":"exec sleep 30"}]]"#);
    pi.prompt("hang").await.unwrap();
    timeout(Duration::from_secs(20), async {
        while !matches!(pi.next().await.unwrap().1, Record::ToolExecutionStart { .. }) {}
    })
    .await
    .expect("tool started");
    pi.abort().await.unwrap();
    let aborted = timeout(Duration::from_secs(20), pi.settled(|_| {})).await.expect("settled in time").unwrap();
    assert!(aborted);
}

#[tokio::test]
async fn rejected_command_is_an_error() {
    let (mut pi, _script) = fake("reject", "[[{\"bash\":\"sleep 1\"}]]");
    pi.prompt("one").await.unwrap();
    pi.prompt("two while running").await.unwrap(); // no streamingBehavior: Pi refuses
    let err = timeout(Duration::from_secs(20), pi.settled(|_| {})).await.expect("in time").unwrap_err();
    assert!(err.to_string().contains("pi rejected prompt"), "{err}");
}

#[tokio::test]
async fn session_flag_keeps_prompts_in_the_file_and_replies_to_them() {
    let session = Tmp::new("chat.jsonl");
    std::fs::write(&*session, "{\"earlier\":1}\n").unwrap();
    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_fake-pi"));
    cmd.args(["--mode", "rpc", "--session"]).arg(&*session);
    let mut pi = Client::spawn(cmd).unwrap();
    pi.prompt("hi").await.unwrap();
    let mut lines = vec![];
    timeout(Duration::from_secs(20), pi.settled(|l| lines.push(l.to_string()))).await.expect("settled in time").unwrap();
    assert!(lines.iter().any(|l| l.contains("you said: hi")));
    pi.prompt("$ echo ran").await.unwrap();
    lines.clear();
    timeout(Duration::from_secs(20), pi.settled(|l| lines.push(l.to_string()))).await.expect("settled in time").unwrap();
    assert!(lines.iter().any(|l| l.contains("ran\\n")), "the shell command ran");
    let file = std::fs::read_to_string(&*session).unwrap();
    assert_eq!(file.lines().count(), 3, "the earlier line, then both prompts: {file}");
}

#[tokio::test]
async fn ask_blocks_on_a_ui_request_until_its_response_arrives() {
    let session = Tmp::new("ask.jsonl");
    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_fake-pi"));
    cmd.args(["--mode", "rpc", "--session"]).arg(&*session);
    let mut pi = Client::spawn(cmd).unwrap();
    let mut seen = vec![];
    for (message, kind, answer, said) in [
        ("ask choice Which? | a | b", "choice", r#"{"value":"b"}"#, "got: b"),
        ("ask confirm Sure?", "confirm", r#"{"confirmed":false}"#, "got: no"),
        ("ask text Name?", "text", r#"{"cancelled":true}"#, "got: "),
    ] {
        pi.prompt(message).await.unwrap();
        let (id, options) = timeout(Duration::from_secs(20), async {
            loop {
                let (_, record) = pi.next().await.expect("fake pi alive");
                if let Some((id, k, title, options)) = record.question() {
                    assert_eq!(k, kind);
                    assert!(title == "Which?" || title == "Sure?" || title == "Name?");
                    return (id.to_string(), options.to_vec());
                }
            }
        })
        .await
        .expect("a question");
        assert_eq!(options.len(), if kind == "choice" { 2 } else { 0 });
        let mut response: serde_json::Value = serde_json::from_str(answer).unwrap();
        (response["type"], response["id"]) = ("extension_ui_response".into(), id.into());
        pi.write_raw(&format!("{response}\n")).await.unwrap();
        seen.clear();
        timeout(Duration::from_secs(20), pi.settled(|l| seen.push(l.to_string()))).await.expect("settled once answered").unwrap();
        assert!(seen.iter().any(|l| l.contains(&format!("\"text\":\"{said}\""))), "{said}: {seen:?}");
    }
}

#[tokio::test]
async fn memory_update_is_an_editor_request_that_blocks_on_its_response() {
    let session = Tmp::new("memory.jsonl");
    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_fake-pi"));
    cmd.args(["--mode", "rpc", "--session"]).arg(&*session);
    let mut pi = Client::spawn(cmd).unwrap();
    for (answer, said) in [("ok", "got: Memory saved."), ("too long", "got: too long")] {
        pi.prompt("memory likes tabs").await.unwrap();
        let (id, content) = timeout(Duration::from_secs(20), async {
            loop {
                let (_, record) = pi.next().await.expect("fake pi alive");
                assert!(record.question().is_none(), "an editor dialog is no question for the Operator");
                if let Some((id, content)) = record.memory_update() {
                    return (id.to_string(), content.to_string());
                }
            }
        })
        .await
        .expect("a memory update");
        assert_eq!(content, "likes tabs");
        pi.write_raw(&format!("{}\n", serde_json::json!({"type": "extension_ui_response", "id": id, "value": answer}))).await.unwrap();
        let mut seen = vec![];
        timeout(Duration::from_secs(20), pi.settled(|l| seen.push(l.to_string()))).await.expect("settled once answered").unwrap();
        assert!(seen.iter().any(|l| l.contains(&format!("\"text\":\"{said}\""))), "{said}: {seen:?}");
        assert!(seen.iter().any(|l| l.contains("tool_execution_end") && l.contains(&format!("\"isError\":{}", answer != "ok"))), "{seen:?}");
    }
}
