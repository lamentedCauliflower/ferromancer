mod provision;

use axum::{response::Html, routing::get, Router};
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let db = std::env::var("DATABASE_URL")?;
    let listen = std::env::var("FERRO_LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());

    // Embedded at compile time; sqlx records applied ones, so a re-run is a no-op.
    let pool = PgPoolOptions::new().connect(&db).await?;
    sqlx::migrate!().run(&pool).await?;

    // Gitea may not be up yet, or an Agent may be misconfigured: retry in the background, never block serving.
    let cfg = provision::Config::load()?;
    tokio::spawn(async move {
        while let Err(e) = provision::run(&cfg, &pool).await {
            eprintln!("provisioning agents failed, retrying: {e}");
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
        // ponytail: protection only; ticket 14 turns this into the real sweep.
        let every = std::env::var("FERRO_SWEEP_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(60);
        loop {
            if let Err(e) = provision::protect(&cfg).await {
                eprintln!("protecting repositories failed: {e}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(every)).await;
        }
    });

    let app = Router::new().route("/", get(|| async { Html("<h1>Ferromancer</h1>") }));
    axum::serve(tokio::net::TcpListener::bind(listen).await?, app).await?;
    Ok(())
}
