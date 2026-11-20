//! Starts Runs: takes a free Workspace user from the pool, runs Pi as a transient systemd unit under
//! that user, streams its events into a session file, and records the lifecycle in the `runs` table.
use crate::provision::Config;
use ferromancer::pi;
use sqlx::PgPool;
use std::{
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::{process::Command, sync::{mpsc, oneshot, OwnedSemaphorePermit, Semaphore}};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// `pool1..poolN`, declared in NixOS (nix/guest.nix). N is the global concurrent-Run cap.
struct Pool {
    free: Mutex<Vec<String>>,
    slots: Arc<Semaphore>,
}

/// A Workspace user held by one Run; goes back to the pool on drop.
pub struct Workspace {
    user: String,
    pool: Arc<Pool>,
    _permit: OwnedSemaphorePermit, // released after Drop::drop has returned the user
}

impl Pool {
    fn new(size: usize) -> Arc<Self> {
        Arc::new(Self { free: Mutex::new((1..=size).map(|i| format!("pool{i}")).collect()), slots: Arc::new(Semaphore::new(size)) })
    }

    async fn acquire(self: &Arc<Self>) -> Workspace {
        let permit = self.slots.clone().acquire_owned().await.expect("semaphore is never closed");
        self.take(permit)
    }

    /// `None` when every Workspace is in use.
    fn try_acquire(self: &Arc<Self>) -> Option<Workspace> {
        self.slots.clone().try_acquire_owned().ok().map(|permit| self.take(permit))
    }

    fn take(self: &Arc<Self>, permit: OwnedSemaphorePermit) -> Workspace {
        let user = self.free.lock().unwrap().pop().expect("a permit means a free user");
        Workspace { user, pool: self.clone(), _permit: permit }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.pool.free.lock().unwrap().push(self.user.clone());
    }
}

/// The item a Task Run handles, which holds a Claim on it until the Run ends, and what its Workspace is seeded with.
pub struct Task {
    pub repo: String,
    pub issue: i64,
    /// The Agent's Gitea token.
    pub token: String,
    /// Gitea's address as the Run reaches it: its own loopback, where pasta forwards Gitea's port (nix/guest.nix), e.g. `http://127.0.0.1:3000`.
    pub gitea: String,
    /// What started it: the Runnable's trigger kind.
    pub trigger: &'static str,
    /// A ref to fetch and check out after the clone (a pull request's `refs/pull/N/head`); the default branch when `None`.
    pub checkout: Option<String>,
}

/// A Chat Run's wait for the next message before it ends.
/// ponytail: fixed, and the Workspace is wiped by the unit ending; ticket 53 makes it configurable.
const CHAT_IDLE: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Where Pi finds the Conversation's directory in a Chat Run (ferro-run binds it there), and so its session file.
const SESSION: &str = "/conversation/session.jsonl";

/// A message of the Operator and where its reply goes.
type Turn = (String, oneshot::Sender<String>);

/// What a Chat Run is given: the Conversation it serves, the Agent's Gitea token and address (see `Task`), and the messages to come.
struct Chat {
    conversation: i64,
    token: String,
    gitea: String,
    rx: mpsc::UnboundedReceiver<Turn>,
}

/// The live Chat Run of a Conversation: its Run id and where to send it messages.
struct Live {
    run: i64,
    tx: mpsc::UnboundedSender<Turn>,
}

/// Runs as the pool user in front of Pi. It reads the token from the first line of stdin, so the token is never in
/// argv or a world-readable file, stores it for git, and clones the repo (at its default branch) into $HOME/<dir>,
/// where Pi then starts. $1 is the Agent, $2 the clone URL (empty: no clone, as in a Chat Run), $3 the directory, $4 and $5 Gitea's scheme and host, $6 a ref to check out after the clone (or empty), detached;
/// the rest is Pi's command.
/// ponytail: nixpkgs' `gt` is a USB gadget tool, not Gitea's, so only git is configured; add its login here once Gitea's `gt` is packaged.
const SEED: &str = r#"set -e
umask 077
IFS= read -r token
echo "$4://$1:$token@$5" > "$HOME/.git-credentials"
git config --global credential.helper store
git config --global user.name "$1"
git config --global user.email "$1@bots.invalid"
if [ -n "$2" ]; then git clone -q "$2" "$3"; cd "$3"; fi
[ -z "$6" ] || { git fetch -q origin -- "$6" && git checkout -q FETCH_HEAD; }
shift 6
exec "$@""#;

/// The start of the current UTC day, as a timestamp without a zone.
const DAY_START: &str = "date_trunc('day', now() at time zone 'utc')";

/// USD the Agent's Runs have cost today (UTC): what the cap is checked against, and what the Agent page shows.
pub(crate) async fn spent_today(db: &sqlx::PgPool, agent: &str) -> sqlx::Result<f64> {
    sqlx::query_scalar(&format!("select coalesce(sum(cost), 0) from runs where agent = $1 and started_at >= {DAY_START} at time zone 'utc'")).bind(agent).fetch_one(db).await
}

/// Whether `spent` (USD today) has crossed `cap`; no cap, never. Reaching it exactly is not crossing it.
fn over_cap(spent: f64, cap: Option<f64>) -> bool {
    cap.is_some_and(|cap| spent > cap)
}

pub struct Supervisor {
    cfg: Arc<Config>,
    db: PgPool,
    pool: Arc<Pool>,
    runs_dir: PathBuf,
    /// Conversation to its live Chat Run. Held across the insert of a new Run, so two messages never start two.
    /// ponytail: one lock for all Conversations.
    chats: tokio::sync::Mutex<std::collections::HashMap<i64, Live>>,
}

impl Supervisor {
    pub fn new(cfg: Arc<Config>, db: PgPool, runs_dir: PathBuf) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&runs_dir)?;
        let pool = Pool::new(cfg.max_concurrent_runs);
        Ok(Arc::new(Self { cfg, db, pool, runs_dir, chats: Default::default() }))
    }

    /// Waits for a free Workspace, then starts the Run. Only for callers nothing else waits on (the ctl socket).
    pub async fn start(self: &Arc<Self>, agent: &str, prompt: &str, task: Option<Task>) -> Result<i64> {
        self.start_in(self.pool.acquire().await, agent, prompt, task).await
    }

    /// A free Workspace, or `None` at once: the sweep must never wait for one.
    pub fn try_workspace(&self) -> Option<Workspace> {
        self.pool.try_acquire()
    }

    /// Records the Run and drives it in the background. Returns the Run id.
    /// A `task` seeds the Workspace and, once the Run has ended, releases the Claim on its item.
    pub async fn start_in(self: &Arc<Self>, ws: Workspace, agent: &str, prompt: &str, task: Option<Task>) -> Result<i64> {
        self.launch(ws, agent, prompt, task, None).await
    }

    /// Posts `text` to the Conversation's Chat Run and waits for its reply, starting the Run (which resumes the session
    /// file) when none is live; `None` when that needs a Workspace and none is free. Returns the Run id and the reply.
    /// A Chat Run takes the Agent's Gitea token like a Task Run does, but has no repo and no Claim. The caller has checked the Agent is chatable.
    pub async fn chat(self: &Arc<Self>, conversation: i64, agent: &str, text: String, gitea: &str) -> Result<Option<(i64, String)>> {
        let (reply_tx, reply_rx) = oneshot::channel();
        let mut turn = Some((text, reply_tx));
        let mut chats = self.chats.lock().await;
        // A Run that ended just now has dropped its receiver, which hands the message back.
        let live = chats.get(&conversation).and_then(|l| l.tx.send(turn.take()?).map(|()| l.run).map_err(|back| turn = Some(back.0)).ok());
        let run = match live {
            Some(run) => run,
            None => {
                let Some(ws) = self.pool.try_acquire() else { return Ok(None) };
                let token: String = sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(agent).fetch_one(&self.db).await?;
                let (tx, rx) = mpsc::unbounded_channel();
                tx.send(turn.take().expect("kept unless sent")).expect("rx is alive");
                let run = self.launch(ws, agent, "", None, Some(Chat { conversation, token, gitea: gitea.into(), rx })).await?;
                chats.insert(conversation, Live { run, tx });
                run
            }
        };
        drop(chats);
        Ok(Some((run, reply_rx.await.map_err(|_| "the Chat Run ended before it replied")?)))
    }

    /// `start_in`, or with a `chat` the Run of a Conversation, which takes its messages from the channel instead of `prompt`.
    async fn launch(self: &Arc<Self>, ws: Workspace, agent: &str, prompt: &str, task: Option<Task>, chat: Option<Chat>) -> Result<i64> {
        let session = self.runs_dir.join("pending");
        let trigger = task.as_ref().map(|t| t.trigger).or(chat.as_ref().map(|_| "chat"));
        let id: i64 = sqlx::query_scalar("insert into runs (agent, workspace_user, session_file, repo, issue, trigger, conversation) values ($1, $2, $3, $4, $5, $6, $7) returning id")
            .bind(agent).bind(&ws.user).bind(session.to_str()).bind(task.as_ref().map(|t| &t.repo)).bind(task.as_ref().map(|t| t.issue)).bind(trigger).bind(chat.as_ref().map(|c| c.conversation)).fetch_one(&self.db).await?;
        let (this, agent, prompt) = (self.clone(), agent.to_string(), prompt.to_string());
        tokio::spawn(async move {
            let (state, reason) = match this.drive(id, &ws.user, &agent, &prompt, task.as_ref(), chat).await {
                Ok(done) => done,
                Err(e) => {
                    // Pi never settled or never started: make sure the unit is gone, which also wipes the home.
                    let _ = Command::new("sudo").args(["-n", "ferro-run", "stop", &id.to_string()]).status().await;
                    ("failed", e.to_string())
                }
            };
            let r = sqlx::query("update runs set state = $2, exit_reason = $3, ended_at = now() where id = $1")
                .bind(id).bind(state).bind(&reason).execute(&this.db).await;
            if let Err(e) = r {
                eprintln!("recording the end of run {id} failed: {e}");
            }
            if let Some(t) = task {
                let r = sqlx::query("delete from claims where repo = $1 and issue = $2").bind(&t.repo).bind(t.issue).execute(&this.db).await;
                if let Err(e) = r {
                    eprintln!("releasing the claim of run {id} failed: {e}");
                }
            }
            drop(ws); // only now may another Run take this user
        });
        Ok(id)
    }

    async fn drive(&self, id: i64, user: &str, agent: &str, prompt: &str, task: Option<&Task>, mut chat: Option<Chat>) -> Result<(&'static str, String)> {
        let path = self.runs_dir.join(format!("{id}.jsonl"));
        sqlx::query("update runs set session_file = $2 where id = $1").bind(id).bind(path.to_str()).execute(&self.db).await?;
        let mut file = std::fs::File::create(&path)?;
        let mut pi = pi::Client::spawn(self.command(id, user, agent, task, chat.as_ref()))?;
        if let Some(token) = task.map(|t| &t.token).or(chat.as_ref().map(|c| &c.token)) {
            pi.write_raw(&format!("{token}\n")).await?;
        }
        // A Task Run has the one prompt. A Chat Run answers a message, then waits for the next until it has been idle too long.
        let (mut text, mut reply) = match chat.as_mut() {
            Some(c) => c.rx.recv().await.map(|(t, r)| (t, Some(r))).ok_or("no message to start the Chat Run with")?,
            None => (prompt.to_string(), None),
        };
        // Tokens and cost are summed from Pi's usage events as they come, onto the row (none when Pi reports none); an Agent
        // over its cap for the day is paused until the next UTC midnight and this Run is failed, which stops its unit.
        let (mut tokens, mut cost) = (0i64, 0.0);
        let aborted = 'chat: loop {
            pi.prompt(&text).await?;
            sqlx::query("update runs set state = 'running' where id = $1").bind(id).execute(&self.db).await?;
            let mut turn = String::new(); // this message's events, which the reply is read from
            let aborted = loop {
                let Some((line, record)) = pi.next().await else { return Err(pi::EXITED.into()) };
                drop(writeln!(file, "{line}"));
                if chat.is_some() {
                    turn.push_str(&format!("{line}\n"));
                }
                if let Some(u) = record.usage() {
                    tokens += u.total_tokens as i64;
                    cost += u.cost.total;
                    sqlx::query("update runs set tokens = $2, cost = $3 where id = $1").bind(id).bind(tokens).bind(cost).execute(&self.db).await?;
                    // ponytail: a Run counts toward the UTC day it started in, so one that crosses midnight is not counted in the next.
                    let spent = spent_today(&self.db, agent).await?;
                    if over_cap(spent, self.cfg.daily_cost_cap(agent)) {
                        sqlx::query(&format!("update agents_state set paused_until = ({DAY_START} + interval '1 day') at time zone 'utc' where agent = $1")).bind(agent).execute(&self.db).await?;
                        return Err("cost cap".into());
                    }
                }
                if let Some(end) = record.end() {
                    break end?;
                }
            };
            if let Some(tx) = reply.take() {
                let _ = tx.send(reply_text(&turn));
            }
            // Pi has settled: a Task Run is over, a Chat Run waits for the next message. While it waits, a Pi that has
            // exited ends the Run now, not at the next message.
            let Some(c) = chat.as_mut().filter(|_| !aborted) else { break aborted };
            let idle = tokio::time::sleep(CHAT_IDLE);
            tokio::pin!(idle);
            loop {
                tokio::select! {
                    next = c.rx.recv() => {
                        let Some((t, r)) = next else { break 'chat aborted };
                        (text, reply) = (t, Some(r));
                        break;
                    }
                    () = &mut idle => break 'chat aborted,
                    event = pi.next() => match event {
                        Some((line, _)) => drop(writeln!(file, "{line}")),
                        None => return Err(pi::EXITED.into()),
                    },
                }
            }
        };
        let status = pi.finish().await?;
        Ok(match (aborted, status.success()) {
            (true, _) => ("failed", "aborted".into()),
            (_, false) => ("failed", format!("pi exited with {status}")),
            _ => ("succeeded", "settled".into()),
        })
    }

    /// Runs `ferro-run` (root, via sudo), which holds the launch recipe from spike 02, refuses any user outside the pool and maps the Agent to its Pi bundle.
    /// A Chat Run is also named by its Conversation, which ferro-run binds into the unit, and resumes the Conversation's session file instead of `--no-session`.
    fn command(&self, id: i64, user: &str, agent: &str, task: Option<&Task>, chat: Option<&Chat>) -> Command {
        let mut c = Command::new("sudo");
        c.args(["-n", "ferro-run", "start", &id.to_string(), user, agent]);
        if let Some(chat) = chat {
            c.args(["chat", &chat.conversation.to_string()]);
        }
        c.arg("--");
        // Absolute: systemd-run resolves the command with the helper's own PATH, which holds only systemd.
        let sh = "/run/current-system/sw/bin/sh";
        if let Some(t) = task {
            let (scheme, host) = t.gitea.split_once("://").unwrap_or(("http", &t.gitea));
            let clone_url = format!("{}/{}.git", t.gitea, t.repo);
            c.args([sh, "-c", SEED, "sh", agent, &clone_url, t.repo.rsplit('/').next().unwrap_or(&t.repo), scheme, host, t.checkout.as_deref().unwrap_or("")]);
        } else if let Some(chat) = chat {
            let (scheme, host) = chat.gitea.split_once("://").unwrap_or(("http", &chat.gitea));
            c.args([sh, "-c", SEED, "sh", agent, "", "", scheme, host, ""]);
        }
        if chat.is_some() {
            c.args(self.cfg.pi_command.iter().filter(|a| *a != "--no-session")).args(["--session", SESSION]);
        } else {
            c.args(&self.cfg.pi_command);
        }
        c
    }
}

/// What the assistant said in a message's events (session lines): its text messages, one per line.
fn reply_text(turn: &str) -> String {
    let said = crate::runs::parse(turn).0.into_iter().filter_map(|i| match i {
        crate::runs::Item::Message { role, text } if role == "assistant" => Some(text),
        _ => None,
    });
    said.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_is_the_assistants_text_only() {
        let turn = [
            r#"{"type":"message_end","message":{"role":"user","content":"hi"}}"#,
            r#"{"type":"tool_execution_start","toolCallId":"c","toolName":"bash","args":{}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"one"}]}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"two"}]}}"#,
        ]
        .join("\n");
        assert_eq!(reply_text(&turn), "one\ntwo");
    }

    #[test]
    fn cap_is_crossed_only_above_it() {
        assert!(!over_cap(100.0, None), "null: no cap");
        assert!(!over_cap(0.0, Some(0.0)) && !over_cap(1.0, Some(1.0)), "at the cap is not over it");
        assert!(over_cap(1.001, Some(1.0)));
    }

    #[tokio::test]
    async fn pool_hands_out_distinct_users_and_blocks_when_empty() {
        let pool = Pool::new(2);
        let (a, b) = (pool.acquire().await, pool.acquire().await);
        assert_ne!(a.user, b.user);
        assert!(pool.try_acquire().is_none(), "full pool refuses at once");
        let mut third = Box::pin(pool.acquire());
        assert!(tokio::time::timeout(std::time::Duration::from_millis(50), &mut third).await.is_err(), "cap reached");
        let freed = a.user.clone();
        drop(a);
        assert_eq!(third.await.user, freed);
    }
}
