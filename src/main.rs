mod agents;
mod auth;
mod conversations;
mod escalations;
mod hooks;
mod memory;
mod provision;
mod redact;
mod resolution;
mod runnable;
mod runs;
mod scheduler;
mod supervisor;
#[cfg(test)]
mod testdb;
#[cfg(test)]
mod testgitea;

use axum::{extract::{Request, State}, http::{header, HeaderValue, StatusCode}, middleware::{from_fn, from_fn_with_state, Next}, response::Response, routing::{get, post}, Json, Router};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tower_http::services::{ServeDir, ServeFile};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let db = std::env::var("DATABASE_URL")?;
    let listen = std::env::var("FERRO_LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());

    // Embedded at compile time; sqlx records applied ones, so a re-run is a no-op.
    let pool = PgPoolOptions::new().connect(&db).await?;
    sqlx::migrate!().run(&pool).await?;

    // Gitea may not be up yet, or an Agent may be misconfigured: retry in the background, never block serving.
    let cfg = Arc::new(provision::Config::load()?);
    // Chat Memory (tickets 57, 58): read by Chat Runs, written by the `memory` tool and the Operator's editor.
    let memory_dir: std::path::PathBuf = std::env::var("FERRO_MEMORY_DIR").unwrap_or_else(|_| "/state/ferromancer/memory".into()).into();
    // A Conversation's Pi session file, in a directory per Conversation (`ferro-run` binds it into the Run).
    let conversations_dir: std::path::PathBuf = std::env::var("FERRO_CONVERSATIONS_DIR").unwrap_or_else(|_| "/state/ferromancer/conversations".into()).into();
    let supervisor = supervisor::Supervisor::new(
        cfg.clone(),
        pool.clone(),
        std::env::var("FERRO_RUNS_DIR").unwrap_or_else(|_| "/state/ferromancer/runs".into()).into(),
        conversations_dir.clone(),
        memory_dir.clone(),
    )?;
    // Before a Run can start or a Chat Run be served: the Runs an earlier backend left are interrupted, their units stopped and Claims released.
    let interrupted = supervisor.recover().await?;
    // Runs can also be started by hand over a socket only the backend's user can reach (the sweep is the normal way).
    // Never on the TCP listener: nginx publishes that.
    let ctl_path = std::env::var("FERRO_CTL").unwrap_or_else(|_| "/run/ferromancer/ctl.sock".into());
    let _ = std::fs::remove_file(&ctl_path);
    let ctl = tokio::net::UnixListener::bind(&ctl_path)?;
    let days = cfg.run_retention_days;
    // Retention (ticket 36) runs hourly; this runs it now.
    let retention = Router::new().route("/retention", post(move |State(db): State<sqlx::PgPool>| async move { runs::expire(&db, days).await.map(Json).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())) })).with_state(pool.clone());
    // A full pass on request (ticket 114), for the checks, which would otherwise sleep through sweeps: answered once a pass that started
    // after the request is over (a pass already in flight when it arrives does not count, and no two ever overlap). 204 when it went through,
    // 500 with what failed when any of it did: a 204 for a pass whose sweep failed let a check's `sweeps(3)` pass without testing anything (ticket 131).
    let (pass_tx, mut pass_rx) = tokio::sync::mpsc::channel::<tokio::sync::oneshot::Sender<Result<Vec<String>, Failed>>>(1);
    let passes = Router::new().route("/pass", post(move || { let tx = pass_tx.clone(); async move {
        let (reply, answer) = tokio::sync::oneshot::channel();
        if tx.send(reply).await.is_err() {
            return (StatusCode::INTERNAL_SERVER_ERROR, "no pass loop to run it".to_string());
        }
        match answer.await {
            Ok(Ok(_)) => (StatusCode::NO_CONTENT, String::new()),
            Ok(Err(failed)) => (StatusCode::INTERNAL_SERVER_ERROR, failed.why),
            Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "the pass loop dropped the request".to_string()),
        }
    } }));
    let ctl_app = Router::new().route("/runs", post(start_run)).with_state((supervisor.clone(), cfg.clone())).merge(retention).merge(passes);
    tokio::spawn(async move { axum::serve(ctl, ctl_app).await });

    let login = auth::Auth::from_env(pool.clone(), provision::gitea(&cfg)?);
    // A delivery of Gitea's system webhook (ticket 31) or an unpause (ticket 44) wakes the sweep early. At most one wake-up is kept, so a burst costs one more sweep.
    let wake = Arc::new(tokio::sync::Notify::new());
    let agents = agents::router(pool.clone(), cfg.clone(), wake.clone(), memory_dir);
    let chats = conversations::router(
        pool.clone(),
        cfg.clone(),
        supervisor.clone(),
        provision::gitea(&cfg)?.base.trim_end_matches("/api/v1").into(),
        conversations_dir,
    );
    let api_pool = pool.clone();
    let detail = Router::new().route("/api/runs/{id}", get(runs::detail)).with_state((pool.clone(), days));
    let expiry = pool.clone();
    tokio::spawn(async move {
        loop {
            match runs::expire(&expiry, days).await {
                Ok(n) if n > 0 => eprintln!("retention: removed {n} session files older than {days} days"),
                Ok(_) => {}
                Err(e) => eprintln!("retention failed: {e}"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });
    let cancel = Router::new().route("/api/runs/{id}/cancel", post(runs::cancel)).with_state((pool.clone(), supervisor.clone()));
    let escalations = escalations::router(cfg.clone());
    let hooks = hooks::router(std::env::var("FERRO_WEBHOOK_SECRET_FILE").unwrap_or_else(|_| "/state/ferromancer-oauth/webhook-secret".into()), wake.clone(), cfg.clone());
    tokio::spawn(async move {
        let every = std::time::Duration::from_secs(std::env::var("FERRO_SWEEP_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(60));
        let mut l = Loop::new(cfg, pool, supervisor, every, interrupted);
        loop {
            // The top of a turn: the periodic pass, when one is due, and nothing else (see `Loop::turn`), which logs what failed.
            let _ = l.turn().await;
            tokio::select! {
                _ = tokio::time::sleep_until(l.due) => {},
                _ = wake.notified() => l.woken().await,
                // A requested pass, answered once it is over. `Some` is what keeps a closed channel from running a pass on every turn: `recv()` on it is
                // ready at once with `None`, which does not match, so that one `select!` waits on its other arms instead (ticket 131).
                Some(reply) = pass_rx.recv() => { let _ = reply.send(l.pass().await); },
            }
        }
    });

    // The web UI: static assets built by Nix (FERRO_WEB), index.html for any other path so client-side routes reload.
    let web = std::path::PathBuf::from(std::env::var("FERRO_WEB").unwrap_or_else(|_| "web/dist".into()));
    // All of it needs a session from the Gitea login (Operator only); /auth/* is the way in.
    let app = Router::new()
        .route("/api/me", get(auth::me))
        .route("/api/runs", get(runs::list))
        .route("/api/runs/{id}/events", get(runs::events))
        .fallback_service(ServeDir::new(&web).fallback(ServeFile::new(web.join("index.html"))))
        .with_state(api_pool)
        .merge(chats)
        .merge(agents)
        .merge(escalations)
        .merge(cancel)
        .merge(detail)
        .layer(from_fn_with_state(login.clone(), auth::require))
        .merge(auth::router(login))
        // Outermost, so the logout is covered too.
        .layer(from_fn_with_state(auth::ferro_url(), auth::csrf))
        .layer(from_fn(no_store))
        .merge(hooks);
    axum::serve(tokio::net::TcpListener::bind(listen).await?, app).await?;
    Ok(())
}

/// Only the content-hashed `/assets/` may be cached. Every file in the Nix store has mtime 1, so `Last-Modified` never changes and a browser
/// revalidating a cached index.html would get a 304 for a new build and run the old UI; it is not stored at all, nor are the API's answers.
async fn no_store(req: Request, next: Next) -> Response {
    let hashed = req.uri().path().starts_with("/assets/");
    let mut res = next.run(req).await;
    if !hashed {
        res.headers_mut().entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-store"));
    }
    res
}

/// What a failed pass failed at, and whether it was the provisioning: the loop retries that in 5 s, while protection's or the sweep's failure
/// waits for the interval, as it always did. `/pass` answers `why` with a 500 (ticket 131).
#[derive(Debug)]
pub struct Failed {
    provisioning: bool,
    why: String,
}

/// The main loop's turns, one at a time, and why each is what it is (ticket 131). They live here, not in `main`, so that a test can drive them
/// without a timer (`src/testgitea.rs`): a pass starts at the top of a turn or on a request (`/pass`), passes never overlap because one task runs
/// them, and a wake-up only ever sweeps.
struct Loop {
    cfg: Arc<provision::Config>,
    db: sqlx::PgPool,
    supervisor: Arc<supervisor::Supervisor>,
    /// The periodic interval (`FERRO_SWEEP_SECS`).
    every: std::time::Duration,
    /// When the next periodic pass is due. Only `turn` moves it: a wake-up and a requested pass leave the interval alone.
    due: tokio::time::Instant,
    /// Whether provisioning has succeeded once. Until it has, nothing sweeps, wake-up or not: the Runs an earlier backend left are still interrupted
    /// and uncommented (`announce_interrupted`), and a sweep would start their items again ahead of their comments. A later pass's protection or sweep
    /// failing does not shut it again: those comments went out once it was open (ticket 134).
    provisioned: bool,
    interrupted: Vec<(i64, String, String, i64)>,
}

impl Loop {
    fn new(cfg: Arc<provision::Config>, db: sqlx::PgPool, supervisor: Arc<supervisor::Supervisor>, every: std::time::Duration, interrupted: Vec<(i64, String, String, i64)>) -> Self {
        Loop { cfg, db, supervisor, every, due: tokio::time::Instant::now(), provisioned: false, interrupted }
    }

    /// The pass: provisioning, protection of every repo, the sweep, on the real clock. The periodic turn and a ctl request both run it, and only
    /// ever one at a time, so two passes cannot overlap; a request never moves `due`, so the periodic interval is the same however many it serves.
    /// A failure is logged here, as the loop always did, and also returned: `/pass` answers 500 with it, while the loop goes on (ticket 131).
    async fn pass(&mut self) -> Result<Vec<String>, Failed> {
        let outcome = full_pass(&self.cfg, &self.db, &self.supervisor, &mut self.provisioned, &mut self.interrupted, 0).await;
        if let Err(failed) = &outcome {
            eprintln!("{}", failed.why);
        }
        outcome
    }

    /// The top of a turn: a pass when one is due, and nothing at all otherwise. It is the only place a periodic pass starts and the only place `due`
    /// moves, so a wake-up's turn and a requested pass each cost no second pass on the way round.
    async fn turn(&mut self) -> Option<Result<Vec<String>, Failed>> {
        if tokio::time::Instant::now() < self.due {
            return None;
        }
        let outcome = self.pass().await;
        // A failed provisioning is retried in 5 s, as the next `due`, so the loop is back in its select either way, where a request is answered;
        // protection's or the sweep's failure waits for the interval, as it always did.
        self.due = tokio::time::Instant::now() + match &outcome {
            Err(failed) if failed.provisioning => std::time::Duration::from_secs(5),
            _ => self.every,
        };
        Some(outcome)
    }

    /// A wake-up: the sweep, and nothing else, so a delivery never provisions or protects. Nothing sweeps before a pass has provisioned: the
    /// interrupted Runs' comments (`announce_interrupted`) have not gone out yet, and a sweep would start their items again ahead of them.
    async fn woken(&mut self) {
        if !self.provisioned {
            eprintln!("sweep: woken early before provisioning has gone through: nothing swept");
            return;
        }
        eprintln!("sweep: woken early");
        if let Err(e) = scheduler::sweep(&self.cfg, &self.db, &self.supervisor, &auth::ferro_url(), 0).await {
            eprintln!("sweeping for runnable items failed: {e}");
        }
    }
}

/// The main loop's full pass, in its order and written once, so the tests (`src/testgitea.rs`) drive what the loop drives:
/// provisioning, the comments on the Runs a stop interrupted, the protection of every repo, then the sweep.
/// The shared setup failing (Gitea down, the teams) is the one failure that stops the pass, and the loop retries it in 5 s; a failing Agent
/// is recorded as unhealthy instead. The rest, the Config Mirror's regeneration included, is logged, and the sweep runs whatever happened.
/// `provisioned` makes every pass after the first retry just the unhealthy Agents; `interrupted` is emptied as its comments go out.
/// Returns the repos the sweep could not read (the tests assert on them; `main` has no use for them). `skew` is how far ahead of the real clock the
/// sweep reads it, in seconds: 0 in production, and a test's `SETTLE` to pass a review's quiet period without waiting for it (tickets 130, 131).
/// A protection or sweep failure is reported, not just logged: a requested pass answers 500 for it (ticket 131).
pub async fn full_pass(
    cfg: &provision::Config,
    db: &sqlx::PgPool,
    supervisor: &Arc<supervisor::Supervisor>,
    provisioned: &mut bool,
    interrupted: &mut Vec<(i64, String, String, i64)>,
    skew: i64,
) -> Result<Vec<String>, Failed> {
    // Only the shared setup (Gitea down, teams) fails here; a failing Agent is recorded as unhealthy instead,
    // and each sweep retries just the unhealthy ones, which is how they recover without a restart.
    provision::run(cfg, db, *provisioned).await.map_err(|e| Failed { provisioning: true, why: format!("provisioning failed, retrying: {e}") })?;
    *provisioned = true;
    // Once, with Gitea up and the Agents' tokens in place, before the first sweep starts the items again. Its failure stays a log line: the Runs were
    // taken off the table above (`std::mem::take`), so a later pass has nothing left to comment on.
    if let Err(e) = scheduler::announce_interrupted(cfg, db, &auth::ferro_url(), std::mem::take(interrupted)).await {
        eprintln!("commenting on interrupted runs failed: {e}");
    }
    let mut failed = vec![];
    if let Err(e) = provision::protect(cfg).await {
        failed.push(format!("protecting repositories failed: {e}"));
    }
    let skipped = match scheduler::sweep(cfg, db, supervisor, &auth::ferro_url(), skew).await {
        Ok(skipped) => skipped,
        Err(e) => {
            failed.push(format!("sweeping for runnable items failed: {e}"));
            vec![]
        }
    };
    if failed.is_empty() { Ok(skipped) } else { Err(Failed { provisioning: false, why: failed.join("; ") }) }
}

#[derive(serde::Deserialize)]
struct StartRun {
    agent: String,
    prompt: String,
}

/// Blocks while every Workspace is in use, then returns the new Run's id.
async fn start_run(
    State((supervisor, cfg)): State<(Arc<supervisor::Supervisor>, Arc<provision::Config>)>,
    Json(req): Json<StartRun>,
) -> Result<Json<i64>, (StatusCode, String)> {
    if !cfg.has_agent(&req.agent) {
        return Err((StatusCode::NOT_FOUND, format!("no Agent named {}", req.agent)));
    }
    supervisor.start(&req.agent, &req.prompt, None).await.map(Json).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}
