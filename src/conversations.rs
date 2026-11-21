//! `POST /api/conversations {agent}`: a new Conversation with a chatable Agent.
//! `GET /api/conversations/{id}/questions`: the questions its Chat Run's Agent has asked (`ask_operator`) and the Operator has not yet answered.
//! `POST /api/conversations/{id}/questions/{qid}/answer`: answers one, which Pi receives.
//! `POST /api/conversations/{id}/messages {text}`: posts a message to its Chat Run (started, resuming the session, when none is live) and returns the Run's id at once (202); the reply streams from `/api/runs/{id}/events`.
use crate::{provision::Config, supervisor::Supervisor};
use axum::{extract::{Path, State}, http::StatusCode, routing::{get, post}, Json, Router};
use ferromancer::pi::Answer;
use serde::{Deserialize, Serialize};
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
        .route("/api/conversations/{id}/questions", get(questions))
        .route("/api/conversations/{id}/questions/{qid}/answer", post(answer))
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
        // The Agent's own cap first: it is the one the Operator can wait out (a Run of that Agent has to end), and the pool-full sentence would mislead.
        None => Err(match s.supervisor.at_cap(&agent) {
            Some(cap) => (StatusCode::TOO_MANY_REQUESTS, format!("{agent} is at its limit of {cap} Runs")),
            None => (StatusCode::SERVICE_UNAVAILABLE, "every Workspace is in use".into()),
        }),
    }
}

#[derive(Serialize, sqlx::FromRow)]
struct Question {
    /// The Run asking, and the id to answer by.
    run: i64,
    id: String,
    /// `choice` (answer one of `options`), `text` or `confirm`.
    kind: String,
    title: String,
    options: Vec<String>,
}

/// Pending only: the Run must still be live, since a Run that is over can no longer receive the answer. An answered one shows in the Run's transcript.
async fn questions(State(s): State<Chats>, Path(id): Path<i64>) -> Result<Json<Vec<Question>>, Failure> {
    sqlx::query_as("select q.run, q.id, q.kind, q.title, q.options from questions q join runs r on r.id = q.run
                    where r.conversation = $1 and q.answer is null and r.state in ('starting', 'running') order by q.asked_at")
        .bind(id).fetch_all(&s.db).await.map(Json).map_err(ise)
}

/// The body is Pi's own response: `{"value": ...}` (one of the options for a `choice`, any text for `text`), `{"confirmed": true|false}`
/// for a `confirm`, or `{"cancelled": true}` for any, which the Agent is told is no answer. 204 when Pi has it; 404 for no such question,
/// 409 when it was answered already or its Run is over, 422 for an answer that does not fit the question.
async fn answer(State(s): State<Chats>, Path((id, qid)): Path<(i64, String)>, Json(given): Json<Answer>) -> Result<StatusCode, Failure> {
    let (run, kind, options): (i64, String, Vec<String>) = sqlx::query_as("select q.run, q.kind, q.options from questions q join runs r on r.id = q.run where r.conversation = $1 and q.id = $2 order by q.run desc limit 1")
        .bind(id).bind(&qid).fetch_optional(&s.db).await.map_err(ise)?.ok_or((StatusCode::NOT_FOUND, format!("no question {qid} in Conversation {id}")))?;
    let fits = match (given.cancelled, &given.value, given.confirmed) {
        (Some(true), None, None) => true,
        (None, Some(v), None) => kind == "text" || (kind == "choice" && options.contains(v)),
        (None, None, Some(_)) => kind == "confirm",
        _ => false,
    };
    if !fits {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, format!("not an answer to a {kind} question with options {options:?}")));
    }
    // Only one answer takes it, so two at once never both reach Pi.
    let taken = sqlx::query("update questions set answer = $3 where run = $1 and id = $2 and answer is null")
        .bind(run).bind(&qid).bind(serde_json::to_string(&given).map_err(ise)?).execute(&s.db).await.map_err(ise)?;
    let mut line = serde_json::to_value(&given).map_err(ise)?;
    line["type"] = "extension_ui_response".into();
    line["id"] = qid.into();
    if taken.rows_affected() == 1 && s.supervisor.answer(id, run, line.to_string()).await {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::CONFLICT, "the question was answered already, or its Run is over".into()))
    }
}
