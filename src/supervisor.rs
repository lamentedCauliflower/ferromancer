//! Starts Runs: takes a free Workspace user from the pool, runs Pi as a transient systemd unit under
//! that user, streams its events into a session file, and records the lifecycle in the `runs` table.
use crate::{provision::Config, runnable::leaves_mark, scheduler};
use ferromancer::pi;
use sqlx::PgPool;
use std::{
    collections::HashMap,
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio::{process::Command, sync::{mpsc, OwnedSemaphorePermit, Semaphore}};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// `pool1..poolN`, declared in NixOS (nix/guest.nix). N is the global concurrent-Run cap.
struct Pool {
    free: Mutex<Vec<String>>,
    /// Workspaces held per Agent (Task and Chat Runs alike): what an Agent's own cap is checked against. A capped take checks and counts under this one lock,
    /// so two takers (the sweep, a chat message) can never both pass the check for the last slot.
    live: Mutex<HashMap<String, usize>>,
    slots: Arc<Semaphore>,
}

/// A Workspace user held by one Run; goes back to the pool on drop.
pub struct Workspace {
    user: String,
    agent: String,
    pool: Arc<Pool>,
    _permit: OwnedSemaphorePermit, // released after Drop::drop has returned the user
}

impl Pool {
    fn new(size: usize) -> Arc<Self> {
        Arc::new(Self { free: Mutex::new((1..=size).map(|i| format!("pool{i}")).collect()), live: Default::default(), slots: Arc::new(Semaphore::new(size)) })
    }

    /// Waits for a free Workspace. Not subject to an Agent's cap (only the ctl socket's hand-started Runs wait here), but counted against it.
    async fn acquire(self: &Arc<Self>, agent: &str) -> Workspace {
        let permit = self.slots.clone().acquire_owned().await.expect("semaphore is never closed");
        *self.live.lock().unwrap().entry(agent.into()).or_default() += 1;
        self.take(permit, agent)
    }

    /// `None` when every Workspace is in use, or the Agent already holds `cap` of them.
    fn try_acquire(self: &Arc<Self>, agent: &str, cap: Option<usize>) -> Option<Workspace> {
        let mut live = self.live.lock().unwrap();
        let held = live.entry(agent.into()).or_default();
        if cap.is_some_and(|cap| *held >= cap) {
            return None;
        }
        let permit = self.slots.clone().try_acquire_owned().ok()?;
        *held += 1;
        drop(live);
        Some(self.take(permit, agent))
    }

    /// Workspaces held per Agent right now.
    fn held(&self) -> HashMap<String, usize> {
        self.live.lock().unwrap().clone()
    }

    fn take(self: &Arc<Self>, permit: OwnedSemaphorePermit, agent: &str) -> Workspace {
        let user = self.free.lock().unwrap().pop().expect("a permit means a free user");
        Workspace { user, agent: agent.into(), pool: self.clone(), _permit: permit }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.pool.free.lock().unwrap().push(self.user.clone());
        self.pool.live.lock().unwrap().entry(self.agent.clone()).and_modify(|n| *n -= 1);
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

/// Where Pi finds the Conversation's directory in a Chat Run (ferro-run binds it there), and so its session file.
const SESSION: &str = "/conversation/session.jsonl";

/// Where a Conversation's history as it was when its Chat Run started is kept: beside the Conversation's own directory, which `ferro-run` hands to the Run's
/// pool user, so that this copy stays the backend's and is readable while the Run lasts (`Supervisor::chat` writes it, `conversations` reads it).
pub fn history_path(conversations_dir: &std::path::Path, conversation: i64) -> PathBuf {
    conversations_dir.join(format!("{conversation}.history.jsonl"))
}

/// What a Chat Run is given: the Conversation it serves, the Agent's Gitea token and address (see `Task`), and the messages to come.
struct Chat {
    conversation: i64,
    token: String,
    gitea: String,
    rx: mpsc::UnboundedReceiver<String>,
    /// The Operator's answers to Pi's questions, as the lines to write to Pi (see `Supervisor::answer`).
    answers: mpsc::UnboundedReceiver<String>,
    /// Notified when the sweep wants this Run's Workspace: it ends early if it is idle (`Supervisor::end_idle_chats`).
    idle: Arc<tokio::sync::Notify>,
}

/// The live Chat Run of a Conversation: its Run id and where to send it messages.
struct Live {
    run: i64,
    agent: String,
    tx: mpsc::UnboundedSender<String>,
    answers: mpsc::UnboundedSender<String>,
    /// See `Chat::idle`.
    idle: Arc<tokio::sync::Notify>,
}

/// Runs as the pool user in front of Pi. It reads the token from the first line of stdin, so the token is never in
/// argv or a file, exports it for `gt` (with Gitea's address) and for git's credential helper, which reads it from the environment,
/// and clones the repo (at its default branch) into $HOME/<dir>, where Pi then starts. Only processes of the Run's own user
/// (`/proc/<pid>/environ` is 0400) and its children see it, as with the provider key. $1 is the Agent, $2 the clone URL (empty: no clone, as in a Chat Run), $3 the directory, $4 and $5 Gitea's scheme and host, $6 a ref to check out after the clone (or empty), detached;
/// the rest is Pi's command.
const SEED: &str = r#"set -e
umask 077
IFS= read -r token
export GITEA_TOKEN=$token GITEA_CLI_HOST="$4://$5"
git config --global credential.username "$1"
git config --global credential.helper '!f() { echo password=$GITEA_TOKEN; }; f'
git config --global user.name "$1"
git config --global user.email "$1@bots.invalid"
if [ -n "$2" ]; then git clone -q "$2" "$3"; cd "$3"; fi
[ -z "$6" ] || { git fetch -q origin -- "$6" && git checkout -q FETCH_HEAD; }
shift 6
exec "$@""#;

/// The start of the current UTC day, as a timestamp without a zone.
const DAY_START: &str = "date_trunc('day', now() at time zone 'utc')";

/// USD the Agent's Runs have cost today (UTC), as a subquery with the Agent as `$1`: what the Agent's note shows.
pub(crate) const SPENT_TODAY: &str = "(select coalesce(sum(cost), 0) from runs where agent = $1 and started_at >= date_trunc('day', now() at time zone 'utc') at time zone 'utc')";

pub(crate) async fn spent_today(db: &sqlx::PgPool, agent: &str) -> sqlx::Result<f64> {
    sqlx::query_scalar(&format!("select {SPENT_TODAY}")).bind(agent).fetch_one(db).await
}

/// What the cap is checked against: today's spend less what it was at the Operator's last unpause today (ticket 44), so that unpausing lets the Agent
/// spend a full cap again from there, rather than being paused again by the spend that paused it.
pub(crate) async fn cap_spent(db: &sqlx::PgPool, agent: &str) -> sqlx::Result<f64> {
    sqlx::query_scalar(&format!("select {SPENT_TODAY} - coalesce((select spent_today from agent_actions where agent = $1 and action = 'unpause' and at >= {DAY_START} at time zone 'utc' order by id desc limit 1), 0)"))
        .bind(agent).fetch_one(db).await
}

/// Whether `spent` (USD today) has crossed `cap`; no cap, never. Reaching it exactly is not crossing it.
fn over_cap(spent: f64, cap: Option<f64>) -> bool {
    cap.is_some_and(|cap| spent > cap)
}

/// How long an Agent out of usage is paused when the provider did not say when its usage resets.
/// ponytail: a guess; each probe after it is one Run that costs nothing but two comments on its item.
const USAGE_WAIT_SECS: u64 = 30 * 60;

/// Whether a provider error means the Agent is out of usage or rate limited for now (Pi's own wording for such errors, `pi-ai`'s `utils/retry.js`, and
/// Anthropic's `rate_limit_error`), not that something is wrong with this Run.
fn out_of_usage(error: &str) -> bool {
    let e = error.to_lowercase();
    ["rate limit", "rate_limit", "rate-limit", "usage limit", "usage_limit", "quota", "too many requests", "billing", "budget", "overloaded", "server requested"]
        .iter().any(|p| e.contains(p))
}

/// The seconds the provider asked to wait. Pi reports a `retry-after` longer than its own maximum (60 s) as `Server requested <N>s retry delay`,
/// with provider retries on (`retry.provider.maxRetries`, `nix/bundle.nix`).
fn retry_after(error: &str) -> Option<u64> {
    error.split("Server requested ").nth(1)?.split_once("s retry delay")?.0.parse().ok()
}

pub struct Supervisor {
    pub(crate) cfg: Arc<Config>,
    db: PgPool,
    pool: Arc<Pool>,
    runs_dir: PathBuf,
    /// Where the Conversations' session files are (one directory each, as `ferro-run` binds it).
    conversations_dir: PathBuf,
    /// Where Chat Memory files are (`memory`).
    memory_dir: PathBuf,
    /// Conversation to its live Chat Run. Held across the insert of a new Run, so two messages never start two.
    /// ponytail: one lock for all Conversations.
    chats: tokio::sync::Mutex<std::collections::HashMap<i64, Live>>,
    /// Run id to the signal that cancels it (`cancel`); there while its driver runs, gone before the end is recorded.
    cancels: Mutex<std::collections::HashMap<i64, Arc<tokio::sync::Notify>>>,
    /// How long Pi gets to settle after an abort before the Run is failed and its unit stopped (`FERRO_ABORT_GRACE_SECS`, 30 s when unset or unparsable).
    abort_grace: std::time::Duration,
}

impl Supervisor {
    pub fn new(cfg: Arc<Config>, db: PgPool, runs_dir: PathBuf, conversations_dir: PathBuf, memory_dir: PathBuf) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&runs_dir)?;
        std::fs::create_dir_all(&conversations_dir)?;
        std::fs::create_dir_all(&memory_dir)?;
        let pool = Pool::new(cfg.max_concurrent_runs);
        let abort_grace = std::time::Duration::from_secs(std::env::var("FERRO_ABORT_GRACE_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(30));
        Ok(Arc::new(Self { cfg, db, pool, runs_dir, conversations_dir, memory_dir, chats: Default::default(), cancels: Default::default(), abort_grace }))
    }

    /// Startup recovery (ticket 35), before anything else starts a Run: no Run of an earlier backend is still driven, so every unit is stopped
    /// (ones whose Run had ended too), every Run still `starting` or `running` is marked interrupted, and every Claim is released.
    /// Returns the Task Runs it interrupted as (Run, Agent, repo, item number), for the comment on each item (`scheduler::announce_interrupted`).
    /// A Chat Run is interrupted like any other and has no item. Its pending questions stay as they are: those of a Run that is not
    /// live are not offered and cannot be answered (`conversations`). The Workspace pool starts out free, and `ferro-run` wipes a Workspace before its next Run.
    pub async fn recover(&self) -> Result<Vec<(i64, String, String, i64)>> {
        // A failure is logged, not fatal: `ferro-run start` stops its pool user's units itself before it reuses the user.
        match self.cfg.root_helper(&["stop-all"]).status().await {
            Ok(s) if s.success() => {}
            other => eprintln!("stopping the units of earlier Runs failed: {other:?}"),
        }
        let rows: Vec<(i64, String, Option<String>, Option<i64>)> = sqlx::query_as(
            "update runs set state = 'interrupted', ended_at = now(), exit_reason = 'interrupted: Ferromancer stopped while it ran'
             where state in ('starting', 'running') returning id, agent, repo, issue").fetch_all(&self.db).await?;
        sqlx::query("delete from claims").execute(&self.db).await?;
        Ok(rows.into_iter().filter_map(|(id, agent, repo, issue)| Some((id, agent, repo?, issue?))).collect())
    }

    /// Waits for a free Workspace, then starts the Run. Only for callers nothing else waits on (the ctl socket).
    pub async fn start(self: &Arc<Self>, agent: &str, prompt: &str, task: Option<Task>) -> Result<i64> {
        self.start_in(self.pool.acquire(agent).await, agent, prompt, task).await
    }

    /// A free Workspace for a Run of `agent`, or `None` at once: the sweep must never wait for one. `None` too when the Agent is at its own cap
    /// (`Config::concurrency_cap`), which is checked here, atomically with the take, so a Chat Run starting at the same moment cannot take its last slot.
    pub fn try_workspace(&self, agent: &str) -> Option<Workspace> {
        self.pool.try_acquire(agent, self.cfg.concurrency_cap(agent))
    }

    /// Whether no Workspace is free: the sweep's `try_workspace` that came back empty is then the pool's doing, not an Agent's cap.
    pub fn pool_full(&self) -> bool {
        self.pool.slots.available_permits() == 0
    }

    /// Runs of each Agent live now (Task and Chat), for the evaluator's per-Agent cap.
    pub fn live(&self) -> HashMap<String, usize> {
        self.pool.held()
    }

    /// Ends idle Chat Runs (their Conversations resume in a new Run on the next message), so a Workspace frees for the Runnable work the
    /// sweep could not start: those of `agent` alone when its own cap is what holds work back (ticket 98), all of them when the pool is
    /// full (ticket 53). A Chat Run mid-turn is not idle and is left alone; one that was is asked again at the next sweep.
    /// ponytail: all of them, not just as many as the waiting work needs.
    pub async fn end_idle_chats(&self, agent: Option<&str>) {
        for live in self.chats.lock().await.values().filter(|l| agent.is_none_or(|a| l.agent == a)) {
            live.idle.notify_waiters();
        }
    }

    /// The Agent's own cap, when it is at it: a chat message that got no Workspace was refused because of its cap, not the pool, and can say so.
    pub fn at_cap(&self, agent: &str) -> Option<usize> {
        let cap = self.cfg.concurrency_cap(agent)?;
        (self.live().get(agent).copied().unwrap_or(0) >= cap).then_some(cap)
    }

    /// Records the Run and drives it in the background. Returns the Run id.
    /// A `task` seeds the Workspace and, once the Run has ended, releases the Claim on its item.
    pub async fn start_in(self: &Arc<Self>, ws: Workspace, agent: &str, prompt: &str, task: Option<Task>) -> Result<i64> {
        self.launch(ws, agent, prompt, task, None).await
    }

    /// Tells a live Run's driver to stop (ticket 42); false when no driver has it, because the Run is over or about to be recorded as over.
    /// The caller waits for the end, which is recorded by `launch` as `cancelled`; the unit is stopped first, as for any Run that does not settle.
    pub fn cancel(&self, id: i64) -> bool {
        self.cancels.lock().unwrap().get(&id).map(|n| n.notify_one()).is_some()
    }

    /// Posts `text` to the Conversation's Chat Run, starting the Run (which resumes the session file) when none is live,
    /// and returns the Run id at once; `None` when that needs a Workspace and none is free, or the Agent is at its own cap (`at_cap` tells which). The reply is not waited for:
    /// it streams from the Run's events (`GET /api/runs/{id}/events`).
    /// A Chat Run takes the Agent's Gitea token like a Task Run does, but has no repo and no Claim. The caller has checked the Agent is chatable.
    pub async fn chat(self: &Arc<Self>, conversation: i64, agent: &str, text: String, gitea: &str) -> Result<Option<i64>> {
        let mut turn = Some(text);
        let mut chats = self.chats.lock().await;
        // A Run that ended just now has dropped its receiver, which hands the message back.
        let live = chats.get(&conversation).and_then(|l| l.tx.send(turn.take()?).map(|()| l.run).map_err(|back| turn = Some(back.0)).ok());
        let run = match live {
            Some(run) => run,
            None => {
                let Some(ws) = self.try_workspace(agent) else { return Ok(None) };
                // `ferro-run` hands the Conversation's directory to the pool user for the Run, where its session file is 0600 under that uid, so the
                // backend copies the history so far out first (ticket 108): `conversations`' history reads that copy while this Run is live, and the Run's
                // own stream covers whatever comes after it, so no turn is in both. A Conversation with no session yet copies nothing (an empty history).
                let _ = std::fs::write(
                    history_path(&self.conversations_dir, conversation),
                    std::fs::read(self.conversations_dir.join(conversation.to_string()).join("session.jsonl")).unwrap_or_default(),
                );
                let token: String = sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(agent).fetch_one(&self.db).await?;
                let (tx, rx) = mpsc::unbounded_channel();
                let (answers_tx, answers) = mpsc::unbounded_channel();
                let idle = Arc::new(tokio::sync::Notify::new());
                tx.send(turn.take().expect("kept unless sent")).expect("rx is alive");
                let run = self.launch(ws, agent, "", None, Some(Chat { conversation, token, gitea: gitea.into(), rx, answers, idle: idle.clone() })).await?;
                chats.insert(conversation, Live { run, agent: agent.into(), tx, answers: answers_tx, idle });
                run
            }
        };
        Ok(Some(run))
    }

    /// Hands the Operator's answer (the `extension_ui_response` line for Pi) to the Conversation's live Chat Run, if `run` is it.
    /// False when that Run is over, so Pi will never see the answer.
    pub async fn answer(&self, conversation: i64, run: i64, line: String) -> bool {
        self.chats.lock().await.get(&conversation).is_some_and(|l| l.run == run && l.answers.send(line).is_ok())
    }

    /// `start_in`, or with a `chat` the Run of a Conversation, which takes its messages from the channel instead of `prompt`.
    async fn launch(self: &Arc<Self>, ws: Workspace, agent: &str, prompt: &str, task: Option<Task>, chat: Option<Chat>) -> Result<i64> {
        let session = self.runs_dir.join("pending");
        let trigger = task.as_ref().map(|t| t.trigger).or(chat.as_ref().map(|_| "chat"));
        let id: i64 = sqlx::query_scalar("insert into runs (agent, workspace_user, session_file, repo, issue, trigger, conversation) values ($1, $2, $3, $4, $5, $6, $7) returning id")
            .bind(agent).bind(&ws.user).bind(session.to_str()).bind(task.as_ref().map(|t| &t.repo)).bind(task.as_ref().map(|t| t.issue)).bind(trigger).bind(chat.as_ref().map(|c| c.conversation)).fetch_one(&self.db).await?;
        let (this, agent, prompt) = (self.clone(), agent.to_string(), prompt.to_string());
        let cancel = Arc::new(tokio::sync::Notify::new()); // notify_one keeps its permit, so a cancel before the select below is not lost
        self.cancels.lock().unwrap().insert(id, cancel.clone());
        tokio::spawn(async move {
            let started = std::time::Instant::now();
            let stop = || this.cfg.root_helper(&["stop", &id.to_string()]).status();
            let driven = {
                let mut drive = std::pin::pin!(this.drive(id, &ws.user, &agent, &prompt, task.as_ref(), chat));
                tokio::select! {
                    r = &mut drive => Some(r),
                    () = cancel.notified() => {
                        // Stop the unit until the driver sees Pi's stream end, which is when `ferro-run start` has exited and wiped the Workspace. Once is not enough: a Run
                        // still waiting for its Workspace's wipe has no unit yet, and `start` would go on to make one. ponytail: 30 tries, then the driver is dropped (killing `start`'s sudo).
                        for _ in 0..30 {
                            let _ = stop().await;
                            if tokio::time::timeout(std::time::Duration::from_secs(1), &mut drive).await.is_ok() {
                                break;
                            }
                        }
                        None
                    }
                }
            };
            this.cancels.lock().unwrap().remove(&id);
            let (state, reason) = match driven {
                None => ("cancelled", "cancelled by the Operator".to_string()),
                Some(Ok(done)) => done,
                Some(Err(e)) => {
                    // The unit's runtime limit (ferro-run) kills Pi at the timeout, which is how the Run looks from here; no other
                    // Pi exit comes that late. ponytail: the backend's clock, not the unit's Result, which --collect discards.
                    let limit = this.cfg.run_timeout(&agent);
                    let timed_out = e.to_string() == pi::EXITED && started.elapsed() >= limit;
                    // Pi never settled or never started, or timed out: make sure the unit is gone, which also wipes the home.
                    let _ = stop().await;
                    if timed_out { ("timed_out", format!("run timeout of {}s", limit.as_secs())) } else { ("failed", e.to_string()) }
                }
            };
            let r = sqlx::query("update runs set state = $2, exit_reason = $3, ended_at = now() where id = $1")
                .bind(id).bind(state).bind(&reason).execute(&this.db).await;
            if let Err(e) = r {
                eprintln!("recording the end of run {id} failed: {e}");
            }
            if let Some(t) = task {
                // Ticket 29: the Run's comment on its item, if the Agent left none. A Gitea change, so before the mark (which then covers it) and the Claim (ticket 86).
                if let Err(e) = scheduler::comment_if_silent(&this.cfg, &this.db, &t, &agent, id, state, &reason, &crate::auth::ferro_url()).await {
                    eprintln!("commenting on the end of run {id} failed: {e}");
                }
                // A Resolution's outcome (ticket merge-queue 04): Ferromancer merges or Escalates at once, while the Claim still holds the pull request at the front of its queue.
                if t.trigger == "resolve" {
                    if let Err(e) = scheduler::resolved(&this.cfg, &this.db, &t, &agent, id, state, &reason).await {
                        eprintln!("acting on the end of resolution run {id} failed: {e}");
                    }
                }
                // Before the Claim goes, so that no sweep starts the item again first. Interrupted and cancelled Runs leave no mark (`leaves_mark`), so a still-Runnable item starts a fresh Run at the next sweep.
                // Nor does a Resolution: it is acted on above, and when its Merger also authored the pull request the mark would hold back the Rework its Hand-back owes (merge-queue 05).
                if leaves_mark(state) && t.trigger != "resolve" {
                    if let Err(e) = scheduler::mark_progress(&this.cfg, &this.db, &t.repo, t.issue, &agent, t.trigger != "issue").await {
                        eprintln!("recording the progress mark of run {id} failed: {e}");
                    }
                }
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
        let mut text = match chat.as_mut() {
            Some(c) => c.rx.recv().await.ok_or("no message to start the Chat Run with")?,
            None => prompt.to_string(),
        };
        // Tokens and cost are summed from Pi's usage events as they come, and from a `subagent` call's children when it ends (ticket 95), onto the row (none when Pi reports none); an Agent
        // over its cap for the day is paused until the next UTC midnight and this Run is failed, which stops its unit.
        let (mut tokens, mut cost) = (0i64, 0.0);
        // The error the latest assistant message ended on, if it did: what the Run ends on when Pi settles after it.
        let mut provider_error = None::<String>;
        // A question Pi is blocked on is the Chat Run waiting for the Operator, so the idle timeout runs from it (a Run that
        // never gets its answer ends instead of holding its Workspace for good). Unlike an idle Run it is mid-turn, so a
        // reclaim for Task Runs leaves it be. At the timeout the turn is aborted, which ends the dialog, and the Run ends cleanly.
        let limit = std::time::Duration::from_secs(self.cfg.chat_idle_seconds);
        let (mut waiting, mut deadline, mut abandoned) = (0u32, None::<tokio::time::Instant>, false);
        let mut abort_deadline = None::<tokio::time::Instant>;
        let aborted = 'chat: loop {
            pi.prompt(&text).await?;
            sqlx::query("update runs set state = 'running' where id = $1").bind(id).execute(&self.db).await?;
            let aborted = loop {
                let next = tokio::select! {
                    next = pi.next() => next,
                    Some(answer) = async { match chat.as_mut() { Some(c) => c.answers.recv().await, None => std::future::pending().await } } => {
                        drop(writeln!(file, "{answer}"));
                        pi.write_raw(&format!("{answer}\n")).await?;
                        waiting = waiting.saturating_sub(1);
                        deadline = (waiting > 0).then(|| tokio::time::Instant::now() + limit);
                        continue;
                    }
                    () = async { match deadline { Some(d) => tokio::time::sleep_until(d).await, None => std::future::pending().await } } => {
                        pi.abort().await?;
                        (abandoned, deadline, abort_deadline) = (true, None, Some(tokio::time::Instant::now() + self.abort_grace));
                        continue;
                    }
                    // A Pi that ignores the abort never settles: fail the Run, and the caller stops its unit.
                    () = async { match abort_deadline { Some(d) => tokio::time::sleep_until(d).await, None => std::future::pending().await } } => return Err("abort timed out".into()),
                };
                let Some((line, record)) = next else { return Err(pi::EXITED.into()) };
                // A Task Run has no ask_operator, so only a Chat Run's Pi raises questions. Recorded before the line is written, which is
                // what shows it to the UI: the Operator cannot answer one that is not there yet.
                if let (true, Some((qid, kind, title, options))) = (chat.is_some(), record.question()) {
                    sqlx::query("insert into questions (run, id, kind, title, options) values ($1, $2, $3, $4, $5)")
                        .bind(id).bind(qid).bind(kind).bind(title).bind(options).execute(&self.db).await?;
                    waiting += 1;
                    deadline = Some(tokio::time::Instant::now() + limit);
                }
                // The `memory` tool's update (a Chat Run's Pi only: a Task Run has no such tool). Pi blocks until it gets the answer.
                // The record names the Conversation it came from (ticket 58), so the operator can trace and remove a wrong note.
                if let (Some(c), Some((request, content))) = (chat.as_ref(), record.memory_update()) {
                    let value = crate::memory::replace(&self.memory_dir, agent, content, crate::memory::Change::tool(c.conversation)).err().unwrap_or_else(|| "ok".into());
                    pi.write_raw(&format!("{}\n", serde_json::json!({"type": "extension_ui_response", "id": request, "value": value}))).await?;
                }
                drop(writeln!(file, "{line}"));
                if let Some(e) = record.assistant_error() {
                    provider_error = e;
                }
                if let Some(u) = record.usage().or_else(|| record.subagent_usage()) {
                    tokens += u.total_tokens as i64;
                    cost += u.cost.total;
                    sqlx::query("update runs set tokens = $2, cost = $3 where id = $1").bind(id).bind(tokens).bind(cost).execute(&self.db).await?;
                    // ponytail: a Run counts toward the UTC day it started in, so one that crosses midnight is not counted in the next.
                    let spent = cap_spent(&self.db, agent).await?;
                    if over_cap(spent, self.cfg.daily_cost_cap(agent)) {
                        sqlx::query(&format!("update agents_state set paused_until = ({DAY_START} + interval '1 day') at time zone 'utc' where agent = $1")).bind(agent).execute(&self.db).await?;
                        return Err("cost cap".into());
                    }
                }
                if let Some(end) = record.end() {
                    break end?;
                }
            };
            abort_deadline = None;
            // Pi has settled: a Task Run is over, a Chat Run waits for the next message. While it waits, a Pi that has
            // exited ends the Run now, not at the next message.
            let Some(c) = chat.as_mut().filter(|_| !aborted && !abandoned) else { break aborted };
            // Created before the wait, so a wake-up between two of its polls is not missed.
            let idle = tokio::time::timeout(limit, c.idle.notified());
            tokio::pin!(idle);
            loop {
                tokio::select! {
                    next = c.rx.recv() => {
                        let Some(t) = next else { break 'chat aborted };
                        text = t;
                        break;
                    }
                    // Timed out or reclaimed. Closing the channel makes a message sent from now on fail, so its sender starts a new Run
                    // (`chat`), and leaves the ones already sent to be read, so none is lost to the end.
                    _ = &mut idle => {
                        c.rx.close();
                        let Ok(t) = c.rx.try_recv() else { break 'chat aborted };
                        text = t;
                        break;
                    }
                    event = pi.next() => match event {
                        Some((line, _)) => drop(writeln!(file, "{line}")),
                        None => return Err(pi::EXITED.into()),
                    },
                }
            }
        };
        let status = pi.finish().await?;
        // Pi settles cleanly on a provider error once its retries are spent, so a Task Run that ended on one did nothing. Out of usage, the Agent is paused
        // until the provider said it resets and the Run is `interrupted`: it leaves no mark and uses no Rework cycle, so the item runs again once the
        // pause is over, instead of every item the Agent is given being spent on nothing. Any other error fails the Run as usual, with its message.
        // A Chat Run goes on: the Operator sees the error and the next message tries again.
        if let (None, false, Some(e)) = (&chat, aborted, provider_error) {
            if !out_of_usage(&e) {
                return Ok(("failed", format!("provider error: {e}")));
            }
            let wait = retry_after(&e).unwrap_or(USAGE_WAIT_SECS);
            let until: String = sqlx::query_scalar("update agents_state set paused_until = greatest(paused_until, now() + make_interval(secs => $2)) where agent = $1
                returning to_char(paused_until at time zone 'UTC', 'YYYY-MM-DD HH24:MI \"UTC\"')").bind(agent).bind(wait as f64).fetch_one(&self.db).await?;
            return Ok(("interrupted", format!("out of usage, paused until {until}: {e}")));
        }
        Ok(match (aborted, status.success()) {
            _ if abandoned => ("succeeded", "idle: a question was never answered".into()),
            (true, _) => ("failed", "aborted".into()),
            (_, false) => ("failed", format!("pi exited with {status}")),
            _ => ("succeeded", "settled".into()),
        })
    }

    /// Runs `ferro-run` (root, via sudo), which holds the launch recipe from spike 02, refuses any user outside the pool and maps the Agent to its Pi bundle.
    /// A Chat Run is also named by its Conversation, which ferro-run binds into the unit, and resumes the Conversation's session file instead of `--no-session`.
    fn command(&self, id: i64, user: &str, agent: &str, task: Option<&Task>, chat: Option<&Chat>) -> Command {
        let id = id.to_string();
        let mut c = self.cfg.root_helper(&["start", &id, user, agent]);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_is_crossed_only_above_it() {
        assert!(!over_cap(100.0, None), "null: no cap");
        assert!(!over_cap(0.0, Some(0.0)) && !over_cap(1.0, Some(1.0)), "at the cap is not over it");
        assert!(over_cap(1.001, Some(1.0)));
    }

    #[test]
    fn out_of_usage_is_told_from_other_provider_errors_and_its_wait_read() {
        let anthropic = r#"Server requested 18000s retry delay (max: 60s). 429 {"type":"error","error":{"type":"rate_limit_error","message":"This request would exceed your account's rate limit."}}"#;
        assert!(out_of_usage(anthropic) && retry_after(anthropic) == Some(18000));
        assert!(out_of_usage("insufficient_quota") && out_of_usage("Monthly usage limit reached") && out_of_usage("529 Overloaded"));
        assert_eq!(retry_after("429 Too Many Requests"), None, "no wait given: the fallback");
        assert!(!out_of_usage(r#"400 {"type":"error","error":{"type":"invalid_request_error","message":"prompt is too long"}}"#));
    }

    #[tokio::test]
    async fn pool_hands_out_distinct_users_and_blocks_when_empty() {
        let pool = Pool::new(2);
        let (a, b) = (pool.acquire("dev").await, pool.acquire("dev").await);
        assert_ne!(a.user, b.user);
        assert!(pool.try_acquire("dev", None).is_none(), "full pool refuses at once");
        let mut third = Box::pin(pool.acquire("dev"));
        assert!(tokio::time::timeout(std::time::Duration::from_millis(50), &mut third).await.is_err(), "cap reached");
        let freed = a.user.clone();
        drop(a);
        assert_eq!(third.await.user, freed);
    }

    #[test]
    fn an_agents_cap_and_the_global_one_both_hold() {
        let pool = Pool::new(3);
        let one = Some(1);
        let a = pool.try_acquire("dev", one).expect("the first");
        assert!(pool.try_acquire("dev", one).is_none(), "dev is at its cap, with Workspaces free");
        let b = pool.try_acquire("other", one).expect("another Agent is not held back");
        let c = pool.try_acquire("dev", None).expect("no cap of its own: the pool only");
        assert!(pool.try_acquire("third", None).is_none(), "global cap: three held");
        assert_eq!(pool.held().get("dev"), Some(&2), "a Run started without the cap is counted");
        drop(a);
        assert!(pool.try_acquire("dev", one).is_none(), "dev still holds one (the uncapped start), so cap 1 is reached");
        drop(c);
        let d = pool.try_acquire("dev", one).expect("a Run ended: its slot is back");
        assert!(pool.try_acquire("dev", one).is_none());
        drop((b, d));
        assert_eq!(pool.held().values().sum::<usize>(), 0);
    }
}
