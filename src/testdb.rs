//! A throwaway Postgres for the tests that need real SQL (query plans, the sweep's folds): `initdb` and `postgres` come from PATH (the devenv shell and the package's
//! check phase have them). It listens on a socket in its own temp directory only, and is stopped and removed when the `TempPg` drops.
use sqlx::{postgres::PgConnectOptions, PgPool};
use std::{path::PathBuf, process::{Child, Command, Stdio}};

pub struct TempPg {
    child: Child,
    dir: PathBuf,
}

impl TempPg {
    /// The socket's directory, for a second database's server (`src/testgitea.rs`).
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }
}

impl Drop for TempPg {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A directory of its own under the system temp dir: the tests share one process, so the name carries the count. `src/testgitea.rs` names its Gitea
/// and its own directory the same way.
pub fn temp_dir(prefix: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    std::env::temp_dir().join(format!("{prefix}-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)))
}

/// A migrated database, and the server that keeps it alive.
pub async fn migrated() -> (PgPool, TempPg) {
    let dir = temp_dir("ferro-pg");
    let data = dir.join("data");
    // `-N`: the cluster is thrown away, so syncing it to disk buys nothing.
    let init = Command::new("initdb").args(["-N", "-A", "trust", "-U", "postgres", "--no-locale", "-E", "UTF8", "-D"]).arg(&data).output().expect("initdb not on PATH");
    assert!(init.status.success(), "{}", String::from_utf8_lossy(&init.stderr));
    let child = Command::new("postgres").arg("-D").arg(&data).arg("-k").arg(&dir).args(["-c", "listen_addresses=", "-c", "fsync=off"]).stderr(Stdio::null()).spawn().expect("postgres not on PATH");
    let pg = TempPg { child, dir };
    let options = PgConnectOptions::new().socket(&pg.dir).username("postgres");
    // Gives up after 10 s, when the server did not come up.
    let mut tries = 0;
    let pool = loop {
        match PgPool::connect_with(options.clone()).await {
            Ok(pool) => break pool,
            Err(e) if tries == 100 => panic!("postgres did not start: {e}"),
            Err(_) => tries += 1,
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    sqlx::migrate!().run(&pool).await.unwrap();
    (pool, pg)
}

/// `n` Runs of a varied past: Task Runs on about 20000 items (five or so each), every fifth a chat's (no repo), a few in each state and trigger, and one value per column that only
/// 1 in 2000 have (`rare`, `o/rare`, `cancelled`, `x`), so that a filter on it matches few Runs. Start times repeat (whole seconds, ties) and are not in id order.
pub async fn seed(db: &PgPool, n: i32) {
    sqlx::query("insert into runs (agent, workspace_user, state, started_at, trigger, repo, issue)
        select case when i % 2000 = 0 then 'rare' else 'a' || (i % 3) end, 'pool1',
               case when i % 2000 = 1 then 'cancelled' when i % 7 = 0 then 'interrupted' else (array['succeeded', 'failed', 'timed_out'])[1 + i % 3] end,
               timestamptz '2026-01-01' + (i * 7 % 100000) * interval '1 second' + (i % 3) * interval '400 milliseconds',
               case when i % 2000 = 3 then 'x' else (array['issue', 'review', 'rework', 'rework'])[1 + i % 4] end,
               case when i % 5 = 0 then null when i % 2000 = 2 then 'o/rare' else 'o/r' || (i % 40) end,
               case when i % 5 = 0 then null else i % 499 end
        from generate_series(1, $1) i").bind(n).execute(db).await.unwrap();
    sqlx::query("analyze runs").execute(db).await.unwrap();
}
