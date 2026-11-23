mod agents;
mod auth;
mod conversations;
mod escalations;
mod hooks;
mod memory;
mod provision;
mod runnable;
mod runs;
mod scheduler;
mod supervisor;
#[cfg(test)]
mod testdb;
#[cfg(test)]
mod testgitea;

use axum::{extract::State, http::StatusCode, middleware::from_fn_with_state, routing::{get, post}, Json, Router};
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
    let mut interrupted = supervisor.recover().await?;
    // Runs can also be started by hand over a socket only the backend's user can reach (the sweep is the normal way).
    // Never on the TCP listener: nginx publishes that.
    let ctl_path = std::env::var("FERRO_CTL").unwrap_or_else(|_| "/run/ferromancer/ctl.sock".into());
    let _ = std::fs::remove_file(&ctl_path);
    let ctl = tokio::net::UnixListener::bind(&ctl_path)?;
    let days = cfg.run_retention_days;
    // Retention (ticket 36) runs hourly; this runs it now.
    let retention = Router::new().route("/retention", post(move |State(db): State<sqlx::PgPool>| async move { runs::expire(&db, days).await.map(Json).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())) })).with_state(pool.clone());
    // A full pass on request (ticket 114), for the checks, which would otherwise sleep through sweeps: answered once a pass that started
    // after the request is over, 204 or 500 (a pass already in flight when it arrives does not count, and no two ever overlap).
    let (pass_tx, mut pass_rx) = tokio::sync::mpsc::channel(1);
    let passes = Router::new().route("/pass", post(move || { let tx = pass_tx.clone(); async move {
        let (reply, answer) = tokio::sync::oneshot::channel();
        if tx.send(reply).await.is_err() || !matches!(answer.await, Ok(true)) { StatusCode::INTERNAL_SERVER_ERROR } else { StatusCode::NO_CONTENT }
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
        let mut provisioned = false;
        // The periodic pass (provisioning, protection of every repo, the sweep) is due at `due`; a wake-up only runs the sweep, and never moves `due`.
        let mut due = tokio::time::Instant::now();
        loop {
            if tokio::time::Instant::now() >= due {
                // A failed provisioning is retried in 5 s, as the next `due`, so the loop is in its select either way, where a request is answered.
                let ok = pass(&cfg, &pool, &supervisor, &mut provisioned, &mut interrupted).await;
                due = tokio::time::Instant::now() + if ok { every } else { std::time::Duration::from_secs(5) };
            } else if let Err(e) = scheduler::sweep(&cfg, &pool, &supervisor, &auth::ferro_url(), scheduler::now()).await {
                eprintln!("sweeping for runnable items failed: {e}");
            }
            tokio::select! {
                _ = tokio::time::sleep_until(due) => {},
                _ = wake.notified() => eprintln!("sweep: woken early"),
                // A requested pass, which never moves `due`: the periodic interval is the same however many are asked for.
                reply = pass_rx.recv() => if let Some(reply) = reply { let _ = reply.send(pass(&cfg, &pool, &supervisor, &mut provisioned, &mut interrupted).await); },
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
        .merge(hooks);
    axum::serve(tokio::net::TcpListener::bind(listen).await?, app).await?;
    Ok(())
}

/// One full pass (`full_pass`) with the loop's clock and log line; whether it went through. The periodic pass and the ctl socket's
/// request both run it here, so the two can never overlap.
async fn pass(
    cfg: &provision::Config,
    db: &sqlx::PgPool,
    supervisor: &Arc<supervisor::Supervisor>,
    provisioned: &mut bool,
    interrupted: &mut Vec<(i64, String, String, i64)>,
) -> bool {
    match full_pass(cfg, db, supervisor, provisioned, interrupted, scheduler::now()).await {
        Ok(_) => true,
        Err(e) => {
            eprintln!("provisioning failed, retrying: {e}");
            false
        }
    }
}

/// The main loop's full pass, in its order and written once, so the tests (`src/testgitea.rs`) drive what the loop drives:
/// provisioning, the comments on the Runs a stop interrupted, the protection of every repo, then the sweep.
/// Only the shared setup failing (Gitea down, the teams) is an error, which the loop retries in 5 s; the rest, the Config Mirror's
/// regeneration included, are logged, as they always were. `provisioned` makes
/// every pass after the first retry just the unhealthy Agents; `interrupted` is emptied as its comments go out.
/// Returns the repos the sweep could not read (the tests assert on them; `main` has no use for them). `now` is the sweep's clock, in seconds since the
/// epoch: `main` passes the real one (`scheduler::now`) and a test a skewed one (ticket 130).
pub async fn full_pass(
    cfg: &provision::Config,
    db: &sqlx::PgPool,
    supervisor: &Arc<supervisor::Supervisor>,
    provisioned: &mut bool,
    interrupted: &mut Vec<(i64, String, String, i64)>,
    now: i64,
) -> Result<Vec<String>, Box<dyn std::error::Error + Send + Sync>> {
    // Only the shared setup (Gitea down, teams) fails here; a failing Agent is recorded as unhealthy instead,
    // and each sweep retries just the unhealthy ones, which is how they recover without a restart.
    provision::run(cfg, db, *provisioned).await?;
    *provisioned = true;
    // Once, with Gitea up and the Agents' tokens in place, before the first sweep starts the items again.
    if let Err(e) = scheduler::announce_interrupted(cfg, db, &auth::ferro_url(), std::mem::take(interrupted)).await {
        eprintln!("commenting on interrupted runs failed: {e}");
    }
    if let Err(e) = provision::protect(cfg).await {
        eprintln!("protecting repositories failed: {e}");
    }
    Ok(match scheduler::sweep(cfg, db, supervisor, &auth::ferro_url(), now).await {
        Ok(skipped) => skipped,
        Err(e) => {
            eprintln!("sweeping for runnable items failed: {e}");
            vec![]
        }
    })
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
