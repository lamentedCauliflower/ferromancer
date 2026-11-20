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
use tokio::{process::Command, sync::{OwnedSemaphorePermit, Semaphore}};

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

/// Runs as the pool user in front of Pi. It reads the token from the first line of stdin, so the token is never in
/// argv or a world-readable file, stores it for git, and clones the repo (at its default branch) into $HOME/<dir>,
/// where Pi then starts. $1 is the Agent, $2 the clone URL, $3 the directory, $4 and $5 Gitea's scheme and host, $6 a ref to check out after the clone (or empty), detached;
/// the rest is Pi's command.
/// ponytail: nixpkgs' `gt` is a USB gadget tool, not Gitea's, so only git is configured; add its login here once Gitea's `gt` is packaged.
const SEED: &str = r#"set -e
umask 077
IFS= read -r token
echo "$4://$1:$token@$5" > "$HOME/.git-credentials"
git config --global credential.helper store
git config --global user.name "$1"
git config --global user.email "$1@bots.invalid"
git clone -q "$2" "$3"
cd "$3"
[ -z "$6" ] || { git fetch -q origin -- "$6" && git checkout -q FETCH_HEAD; }
shift 6
exec "$@""#;

/// The start of the current UTC day, as a timestamp without a zone.
const DAY_START: &str = "date_trunc('day', now() at time zone 'utc')";

/// Whether `spent` (USD today) has crossed `cap`; no cap, never. Reaching it exactly is not crossing it.
fn over_cap(spent: f64, cap: Option<f64>) -> bool {
    cap.is_some_and(|cap| spent > cap)
}

pub struct Supervisor {
    cfg: Arc<Config>,
    db: PgPool,
    pool: Arc<Pool>,
    runs_dir: PathBuf,
}

impl Supervisor {
    pub fn new(cfg: Arc<Config>, db: PgPool, runs_dir: PathBuf) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&runs_dir)?;
        let pool = Pool::new(cfg.max_concurrent_runs);
        Ok(Arc::new(Self { cfg, db, pool, runs_dir }))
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
        let session = self.runs_dir.join("pending");
        let id: i64 = sqlx::query_scalar("insert into runs (agent, workspace_user, session_file, repo, issue, trigger) values ($1, $2, $3, $4, $5, $6) returning id")
            .bind(agent).bind(&ws.user).bind(session.to_str()).bind(task.as_ref().map(|t| &t.repo)).bind(task.as_ref().map(|t| t.issue)).bind(task.as_ref().map(|t| t.trigger)).fetch_one(&self.db).await?;
        let (this, agent, prompt) = (self.clone(), agent.to_string(), prompt.to_string());
        tokio::spawn(async move {
            let (state, reason) = match this.drive(id, &ws.user, &agent, &prompt, task.as_ref()).await {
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

    async fn drive(&self, id: i64, user: &str, agent: &str, prompt: &str, task: Option<&Task>) -> Result<(&'static str, String)> {
        let path = self.runs_dir.join(format!("{id}.jsonl"));
        sqlx::query("update runs set session_file = $2 where id = $1").bind(id).bind(path.to_str()).execute(&self.db).await?;
        let mut file = std::fs::File::create(&path)?;
        let mut pi = pi::Client::spawn(self.command(id, user, agent, task))?;
        if let Some(t) = task {
            pi.write_raw(&format!("{}\n", t.token)).await?;
        }
        pi.prompt(prompt).await?;
        sqlx::query("update runs set state = 'running' where id = $1").bind(id).execute(&self.db).await?;
        // Tokens and cost are summed from Pi's usage events as they come, onto the row (none when Pi reports none); an Agent
        // over its cap for the day is paused until the next UTC midnight and this Run is failed, which stops its unit.
        let (mut tokens, mut cost) = (0i64, 0.0);
        let aborted = loop {
            let Some((line, record)) = pi.next().await else { return Err(pi::EXITED.into()) };
            drop(writeln!(file, "{line}"));
            if let Some(u) = record.usage() {
                tokens += u.total_tokens as i64;
                cost += u.cost.total;
                sqlx::query("update runs set tokens = $2, cost = $3 where id = $1").bind(id).bind(tokens).bind(cost).execute(&self.db).await?;
                // ponytail: a Run counts toward the UTC day it started in, so one that crosses midnight is not counted in the next.
                let spent: f64 = sqlx::query_scalar(&format!("select coalesce(sum(cost), 0) from runs where agent = $1 and started_at >= {DAY_START} at time zone 'utc'"))
                    .bind(agent).fetch_one(&self.db).await?;
                if over_cap(spent, self.cfg.daily_cost_cap(agent)) {
                    sqlx::query(&format!("update agents_state set paused_until = ({DAY_START} + interval '1 day') at time zone 'utc' where agent = $1")).bind(agent).execute(&self.db).await?;
                    return Err("cost cap".into());
                }
            }
            if let Some(end) = record.end() {
                break end?;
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
    fn command(&self, id: i64, user: &str, agent: &str, task: Option<&Task>) -> Command {
        let mut c = Command::new("sudo");
        c.args(["-n", "ferro-run", "start", &id.to_string(), user, agent, "--"]);
        if let Some(t) = task {
            // Absolute: systemd-run resolves the command with the helper's own PATH, which holds only systemd.
            let (scheme, host) = t.gitea.split_once("://").unwrap_or(("http", &t.gitea));
            let clone_url = format!("{}/{}.git", t.gitea, t.repo);
            c.args(["/run/current-system/sw/bin/sh", "-c", SEED, "sh", agent, &clone_url, t.repo.rsplit('/').next().unwrap_or(&t.repo), scheme, host, t.checkout.as_deref().unwrap_or("")]);
        }
        c.args(&self.cfg.pi_command);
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
