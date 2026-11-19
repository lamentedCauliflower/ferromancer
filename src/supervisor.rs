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
struct Workspace {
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
        let user = self.free.lock().unwrap().pop().expect("a permit means a free user");
        Workspace { user, pool: self.clone(), _permit: permit }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        self.pool.free.lock().unwrap().push(self.user.clone());
    }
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

    /// Waits for a free Workspace, records the Run and drives it in the background. Returns the Run id.
    pub async fn start(self: &Arc<Self>, agent: &str, prompt: &str) -> Result<i64> {
        let ws = self.pool.acquire().await;
        let session = self.runs_dir.join("pending");
        let id: i64 = sqlx::query_scalar("insert into runs (agent, workspace_user, session_file) values ($1, $2, $3) returning id")
            .bind(agent).bind(&ws.user).bind(session.to_str()).fetch_one(&self.db).await?;
        let (this, prompt) = (self.clone(), prompt.to_string());
        tokio::spawn(async move {
            let (state, reason) = match this.drive(id, &ws.user, &prompt).await {
                Ok(done) => done,
                Err(e) => {
                    // Pi never settled or never started: make sure the unit is gone, which also wipes the home.
                    let _ = Command::new("systemctl").args(["stop", &unit(id)]).status().await;
                    ("failed", e.to_string())
                }
            };
            let r = sqlx::query("update runs set state = $2, exit_reason = $3, ended_at = now() where id = $1")
                .bind(id).bind(state).bind(&reason).execute(&this.db).await;
            if let Err(e) = r {
                eprintln!("recording the end of run {id} failed: {e}");
            }
            drop(ws); // only now may another Run take this user
        });
        Ok(id)
    }

    async fn drive(&self, id: i64, user: &str, prompt: &str) -> Result<(&'static str, String)> {
        let path = self.runs_dir.join(format!("{id}.jsonl"));
        sqlx::query("update runs set session_file = $2 where id = $1").bind(id).bind(path.to_str()).execute(&self.db).await?;
        let mut file = std::fs::File::create(&path)?;
        let mut pi = pi::Client::spawn(self.command(id, user))?;
        pi.prompt(prompt).await?;
        sqlx::query("update runs set state = 'running' where id = $1").bind(id).execute(&self.db).await?;
        let aborted = pi.settled(|line| drop(writeln!(file, "{line}"))).await?;
        let status = pi.finish().await?;
        Ok(match (aborted, status.success()) {
            (true, _) => ("failed", "aborted".into()),
            (_, false) => ("failed", format!("pi exited with {status}")),
            _ => ("succeeded", "settled".into()),
        })
    }

    /// The launch recipe proven in spike 02, minus the namespaces (tickets 19 and 20). The unit wipes the
    /// home, as root, before and after Pi, so it is empty at start and gone at the end whatever happens.
    fn command(&self, id: i64, user: &str) -> Command {
        let wipe = format!("+{FIND} /home/{user} -mindepth 1 -delete");
        let mut c = Command::new("systemd-run");
        c.args(["--system", "--quiet", "--pipe", "--wait", "--collect", &format!("--unit={}", unit(id))])
            .args(["-p", &format!("User={user}"), "-p", "Delegate=yes", "-p", &format!("RuntimeDirectory={user}")])
            .args(["-p", &format!("WorkingDirectory=/home/{user}")])
            .args(["-p", &format!("ExecStartPre={wipe}"), "-p", &format!("ExecStopPost={wipe}")])
            .args(["-E", &format!("HOME=/home/{user}"), "-E", &format!("XDG_RUNTIME_DIR=/run/{user}")])
            .args(["-E", "PATH=/run/wrappers/bin:/run/current-system/sw/bin", "--"])
            .args(&self.cfg.pi_command);
        c
    }
}

const FIND: &str = "/run/current-system/sw/bin/find";

fn unit(id: i64) -> String {
    format!("ferro-run-{id}.service")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn pool_hands_out_distinct_users_and_blocks_when_empty() {
        let pool = Pool::new(2);
        let (a, b) = (pool.acquire().await, pool.acquire().await);
        assert_ne!(a.user, b.user);
        let mut third = Box::pin(pool.acquire());
        assert!(tokio::time::timeout(std::time::Duration::from_millis(50), &mut third).await.is_err(), "cap reached");
        let freed = a.user.clone();
        drop(a);
        assert_eq!(third.await.user, freed);
    }
}
