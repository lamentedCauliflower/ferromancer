//! Client for the subset of Pi's JSONL RPC protocol Ferromancer uses (`pi --mode rpc`).
//!
//! Pi's RPC has no stability guarantee, so the types are hand-written, narrow, and pinned to
//! `PI_VERSION`; the `pi-pin` flake check fails when nixpkgs' Pi moves away from it.
//! Reference: docs/rpc-commands.md and docs/json.md shipped with Pi.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin},
    sync::mpsc,
};

pub const PI_VERSION: &str = "1.5.2";

type Error = Box<dyn std::error::Error + Send + Sync>;

/// Commands written to Pi's stdin.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    Prompt { message: String },
    FollowUp { message: String },
    Abort,
}

#[derive(Serialize)]
struct Frame<'a> {
    id: &'a str,
    #[serde(flatten)]
    command: &'a Command,
}

/// Cumulative provider-reported usage of one assistant response.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub total_tokens: u64,
    pub cost: Cost,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Cost {
    pub total: f64,
}

/// The Operator's answer to a question, as Pi's `extension_ui_response` carries it (docs/rpc-extension-ui.md): `value` for a
/// choice or free text, `confirmed` for a confirmation, or `cancelled` for a dismissed dialog.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancelled: Option<bool>,
}

/// Everything Pi writes to stdout: command responses and session events.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Record {
    Response { id: Option<String>, command: String, success: bool, #[serde(default)] data: Value, error: Option<String> },
    AgentStart,
    AgentEnd,
    /// Pi has no automatic work left; this, not `AgentEnd`, is completion.
    AgentSettled { aborted: bool },
    TurnStart,
    TurnEnd,
    MessageStart { message: Value },
    MessageUpdate { usage: Usage, assistant_message_event: Value },
    MessageEnd { message: Value },
    ToolExecutionStart { tool_call_id: String, tool_name: String, args: Value },
    ToolExecutionEnd { tool_call_id: String, tool_name: String, result: Value, is_error: bool },
    /// A dialog (`select`, `confirm` or `input`) or a notification an extension raised; see `question`.
    ExtensionUiRequest { id: String, method: String, title: Option<String>, options: Option<Vec<String>>, prefill: Option<String> },
    /// Not Pi's: the line the backend writes to the session file when it relays the Operator's answer, so the transcript shows it.
    ExtensionUiResponse { id: String, #[serde(flatten)] answer: Answer },
    #[serde(other)]
    Other,
}

/// Why a run that never settled is over.
pub const EXITED: &str = "pi exited before settling";

impl Record {
    /// What this record says about the run being over: `Ok(aborted)` once it is, an error when Pi rejects a command.
    pub fn end(&self) -> Option<Result<bool, Error>> {
        match self {
            Record::AgentSettled { aborted } => Some(Ok(*aborted)),
            Record::Response { success: false, command, error, .. } => {
                Some(Err(format!("pi rejected {command}: {}", error.as_deref().unwrap_or_default()).into()))
            }
            // An extension consumed the prompt: no run starts, so no settle will follow.
            Record::Response { command, data, .. } if command == "prompt" && data["disposition"] == "handled" => Some(Ok(false)),
            _ => None,
        }
    }

    /// The dialog Pi is blocked on until the Operator answers: its id, kind (`choice`, `text` or `confirm`), title and choices.
    /// Notifications and the like are not questions: they expect no response.
    pub fn question(&self) -> Option<(&str, &'static str, &str, &[String])> {
        let Record::ExtensionUiRequest { id, method, title, options, .. } = self else { return None };
        let kind = match method.as_str() { "select" => "choice", "input" => "text", "confirm" => "confirm", _ => return None };
        Some((id, kind, title.as_deref().unwrap_or_default(), options.as_deref().unwrap_or_default()))
    }

    /// A Chat Memory update from the `memory` extension (nix/extensions/memory): the request's id, which the backend answers with an
    /// `extension_ui_response` (`value`: `ok`, or why it was not saved), and the new content. It is an `editor` dialog, which is no question for the Operator.
    pub fn memory_update(&self) -> Option<(&str, &str)> {
        let Record::ExtensionUiRequest { id, method, title: Some(title), prefill: Some(content), .. } = self else { return None };
        (method == "editor" && title == "ferro:memory").then_some((id, content))
    }

    /// The usage a finished message reports, if it does.
    pub fn usage(&self) -> Option<Usage> {
        let Record::MessageEnd { message } = self else { return None };
        serde_json::from_value(message.get("usage")?.clone()).ok()
    }
}

pub struct Client {
    child: Child, // kill_on_drop
    stdin: ChildStdin,
    rx: mpsc::UnboundedReceiver<(String, Record)>,
    next_id: u64,
}

impl Client {
    /// Spawns `cmd` (Pi, or the fake) and starts reading its stdout. Splits on LF only, as Pi requires.
    pub fn spawn(mut cmd: tokio::process::Command) -> std::io::Result<Self> {
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).kill_on_drop(true).spawn()?;
        let stdin = child.stdin.take().unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                match serde_json::from_str(&line) {
                    Ok(record) => drop(tx.send((line, record))),
                    Err(e) => eprintln!("unparseable pi record ({e}): {line}"),
                }
            }
        });
        Ok(Self { child, stdin, rx, next_id: 0 })
    }

    pub async fn send(&mut self, command: Command) -> std::io::Result<()> {
        self.next_id += 1;
        let id = format!("ferro-{}", self.next_id);
        let mut line = serde_json::to_vec(&Frame { id: &id, command: &command })?;
        line.push(b'\n');
        self.stdin.write_all(&line).await?;
        self.stdin.flush().await
    }

    /// Text for a wrapper around Pi to read before Pi starts (the Workspace seed's token). Not a command.
    pub async fn write_raw(&mut self, text: &str) -> std::io::Result<()> {
        self.stdin.write_all(text.as_bytes()).await?;
        self.stdin.flush().await
    }

    pub async fn prompt(&mut self, message: &str) -> std::io::Result<()> {
        self.send(Command::Prompt { message: message.into() }).await
    }

    pub async fn follow_up(&mut self, message: &str) -> std::io::Result<()> {
        self.send(Command::FollowUp { message: message.into() }).await
    }

    pub async fn abort(&mut self) -> std::io::Result<()> {
        self.send(Command::Abort).await
    }

    /// Closes stdin, which asks Pi to shut down, and waits for it to exit.
    pub async fn finish(mut self) -> std::io::Result<std::process::ExitStatus> {
        drop(self.stdin);
        self.child.wait().await
    }

    /// The next record with its raw line (for the session file); `None` once Pi has exited.
    pub async fn next(&mut self) -> Option<(String, Record)> {
        self.rx.recv().await
    }

    /// Feeds every raw line to `sink` until the run is over; returns whether it was aborted.
    /// A rejected command or an early exit is an error.
    pub async fn settled(&mut self, mut sink: impl FnMut(&str)) -> Result<bool, Error> {
        while let Some((raw, record)) = self.next().await {
            sink(&raw);
            if let Some(end) = record.end() {
                return end;
            }
        }
        Err(EXITED.into())
    }
}
