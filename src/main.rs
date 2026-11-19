use axum::{response::Html, routing::get, Router};
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = std::env::var("DATABASE_URL")?;
    let listen = std::env::var("FERRO_LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());

    // Embedded at compile time; sqlx records applied ones, so a re-run is a no-op.
    let pool = PgPoolOptions::new().connect(&db).await?;
    sqlx::migrate!().run(&pool).await?;

    let app = Router::new().route("/", get(|| async { Html("<h1>Ferromancer</h1>") }));
    axum::serve(tokio::net::TcpListener::bind(listen).await?, app).await?;
    Ok(())
}
