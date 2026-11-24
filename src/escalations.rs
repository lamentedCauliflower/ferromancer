//! `GET /api/escalations`: how many open items are assigned to the Operator, for the UI's "you" light and home note (ticket 45).
//! Gitea's own search answers it as the Operator (an Escalation assigns to them), so it is one request per type rather than one
//! per repo, and the items themselves are listed in Gitea: its assigned-to-me views, which the UI links to.
use crate::provision::{self, Config, Gitea};
use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use reqwest::Method;
use serde::Serialize;
use std::sync::Arc;

type Failure = (StatusCode, String);

#[derive(Serialize)]
struct Counts {
    issues: u64,
    pulls: u64,
}

pub fn router(cfg: Arc<Config>) -> Router {
    Router::new().route("/api/escalations", get(counts)).with_state(cfg)
}

async fn counts(State(cfg): State<Arc<Config>>) -> Result<Json<Counts>, Failure> {
    let g = provision::gitea(&cfg).map_err(ise)?;
    Ok(Json(Counts { issues: assigned(&g, "issues").await.map_err(ise)?, pulls: assigned(&g, "pulls").await.map_err(ise)? }))
}

/// Open items of one type assigned to the Operator, from the search's `X-Total-Count`: `limit=1` keeps the body to one item, which is not read.
/// Only the Operator's admin token can make the search (`assigned` means the authenticated user), whose scope is every repo they can read.
async fn assigned(g: &Gitea, kind: &str) -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
    let path = format!("/repos/issues/search?assigned=true&state=open&type={kind}&limit=1");
    let res = g.as_operator(Method::GET, &path).send().await?.error_for_status()?;
    let total = res.headers().get("X-Total-Count").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse().ok());
    total.ok_or_else(|| "Gitea's issue search answered without X-Total-Count".into())
}

fn ise(e: impl std::fmt::Display) -> Failure {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}
