//! `POST /api/conversations {agent}`: a new Conversation with a chatable Agent.
//! `POST /api/conversations/{id}/messages {text}`: posts a message to its Chat Run (started, resuming the session, when none is live) and returns the Run's id at once (202); the reply streams from `/api/runs/{id}/events`.
use crate::{provision::Config, supervisor::Supervisor};
use axum::{extract::{Path, State}, http::StatusCode, routing::post, Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::sync::Arc;

type Failure = (StatusCode, String);

#[derive(Clone)]
struct Chats {
    db: PgPool,
    cfg: Arc<Config>,
    supervisor: Arc<Supervisor>,
    /// Gitea as a Run reaches it (see `Task`).
    gitea: String,
}

pub fn router(db: PgPool, cfg: Arc<Config>, supervisor: Arc<Supervisor>, gitea: String) -> Router {
    Router::new()
        .route("/api/conversations", post(create))
        .route("/api/conversations/{id}/messages", post(message))
        .with_state(Chats { db, cfg, supervisor, gitea })
}

fn ise(e: impl std::fmt::Display) -> Failure {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

/// The Agent must exist, be chatable, and be neither unhealthy nor paused (a paused one is over its cost cap).
async fn check(s: &Chats, agent: &str) -> Result<(), Failure> {
    if !s.cfg.has_agent(agent) {
        return Err((StatusCode::NOT_FOUND, format!("no Agent named {agent}")));
    }
    if !s.cfg.is_chatable(agent) {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, format!("{agent} is not chatable")));
    }
    let unavailable: bool = sqlx::query_scalar("select exists (select 1 from agents_state where agent = $1 and (not healthy or paused_until > now()))").bind(agent).fetch_one(&s.db).await.map_err(ise)?;
    if unavailable {
        return Err((StatusCode::CONFLICT, format!("{agent} is unhealthy or paused")));
    }
    Ok(())
}

#[derive(Deserialize)]
struct New {
    agent: String,
}

async fn create(State(s): State<Chats>, Json(req): Json<New>) -> Result<(StatusCode, Json<Value>), Failure> {
    check(&s, &req.agent).await?;
    let id: i64 = sqlx::query_scalar("insert into conversations (agent) values ($1) returning id").bind(&req.agent).fetch_one(&s.db).await.map_err(ise)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "agent": req.agent }))))
}

#[derive(Deserialize)]
struct Message {
    text: String,
}

async fn message(State(s): State<Chats>, Path(id): Path<i64>, Json(req): Json<Message>) -> Result<(StatusCode, Json<Value>), Failure> {
    let agent: String = sqlx::query_scalar("select agent from conversations where id = $1").bind(id).fetch_optional(&s.db).await.map_err(ise)?
        .ok_or((StatusCode::NOT_FOUND, format!("no Conversation {id}")))?;
    check(&s, &agent).await?;
    match s.supervisor.chat(id, &agent, req.text, &s.gitea).await.map_err(ise)? {
        Some(run) => Ok((StatusCode::ACCEPTED, Json(json!({ "run": run })))),
        None => Err((StatusCode::SERVICE_UNAVAILABLE, "every Workspace is in use".into())),
    }
}
