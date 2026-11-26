//! `POST /api/conversations {agent}`: a new Conversation with a chatable Agent.
//! `GET /api/conversations`: every Conversation, the most recently used first, with its title and last activity.
//! `GET /api/conversations/{id}`: one Conversation with its history, parsed from its Pi session file.
//! `GET /api/conversations/{id}/questions`: the questions its Chat Run's Agent has asked (`ask_operator`) and the Operator has not yet answered.
//! `GET /api/questions`: those of every Conversation at once, each with its Conversation and Agent, newest first (the home note and the lights' "asks you").
//! `POST /api/conversations/{id}/questions/{qid}/answer`: answers one, which Pi receives.
//! `POST /api/conversations/{id}/messages {text}`: posts a message to its Chat Run (started, resuming the session, when none is live) and returns the Run's id at once (202); the reply streams from `/api/runs/{id}/events`.
use crate::{provision::Config, runs::Item, supervisor::{self, Supervisor}};
use axum::{extract::{Path, State}, http::StatusCode, routing::{get, post}, Json, Router};
use ferromancer::pi::Answer;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::{collections::HashMap, path::PathBuf, sync::Arc};

type Failure = (StatusCode, String);

#[derive(Clone)]
struct Chats {
    db: PgPool,
    cfg: Arc<Config>,
    supervisor: Arc<Supervisor>,
    /// Gitea as a Run reaches it (see `Task`).
    gitea: String,
    /// Where each Conversation's Pi session file is (`<dir>/<id>/session.jsonl`, as `ferro-run` binds it).
    conversations_dir: PathBuf,
}

pub fn router(db: PgPool, cfg: Arc<Config>, supervisor: Arc<Supervisor>, gitea: String, conversations_dir: PathBuf) -> Router {
    Router::new()
        .route("/api/conversations", post(create).get(list))
        .route("/api/conversations/{id}", get(history))
        .route("/api/conversations/{id}/messages", post(message))
        .route("/api/conversations/{id}/questions", get(questions))
        .route("/api/conversations/{id}/questions/{qid}/answer", post(answer))
        .with_state(Chats { db: db.clone(), cfg, supervisor, gitea, conversations_dir })
        .merge(Router::new().route("/api/questions", get(open_questions)).with_state(db))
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

#[derive(Serialize, sqlx::FromRow)]
struct Conversation {
    id: i64,
    agent: String,
    /// Its first message, cut to 80 characters; null until the Operator sends one.
    title: Option<String>,
    created_at: String,
    /// When its last message went in (its creation, while it has none).
    updated_at: String,
}

const COLUMNS: &str = r#"id, agent, title,
    to_char(created_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as created_at,
    to_char(updated_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as updated_at"#;

/// Every Conversation, the most recently used first: the Operator's list (the UI groups them by Agent).
async fn list(State(s): State<Chats>) -> Result<Json<Vec<Conversation>>, Failure> {
    sqlx::query_as(&format!("select {COLUMNS} from conversations order by updated_at desc, id desc")).fetch_all(&s.db).await.map(Json).map_err(ise)
}

#[derive(Serialize)]
struct Detail {
    #[serde(flatten)]
    conversation: Conversation,
    /// The Conversation's live Chat Run, if it has one: the page opens its stream, which replays it from its start.
    run: Option<i64>,
    /// Its Pi session file as the Run transcript's items, oldest first, which the Conversation pane renders like a live chat; empty while it has no messages.
    /// While a Chat Run is live it is the history as it was when that Run started (ticket 108), so it never repeats what the Run's stream replays.
    history: Vec<Item>,
}

async fn history(State(s): State<Chats>, Path(id): Path<i64>) -> Result<Json<Detail>, Failure> {
    let conversation: Conversation = sqlx::query_as(&format!("select {COLUMNS} from conversations where id = $1"))
        .bind(id).fetch_optional(&s.db).await.map_err(ise)?.ok_or((StatusCode::NOT_FOUND, format!("no Conversation {id}")))?;
    let run: Option<i64> = sqlx::query_scalar("select id from runs where conversation = $1 and state in ('starting', 'running') order by id desc limit 1")
        .bind(id).fetch_optional(&s.db).await.map_err(ise)?;
    // A live Chat Run's own file is its pool user's (0600, in a directory `ferro-run` chowns to it), so the history is the copy the backend took when the Run
    // started (`Supervisor::chat`), which stops where the Run's stream begins; with no Run live the file is the backend's again and is the whole history.
    let file = if run.is_some() { supervisor::history_path(&s.conversations_dir, id) } else { s.conversations_dir.join(id.to_string()).join("session.jsonl") };
    let session = tokio::fs::read(file).await.map(|b| crate::redact::redact(String::from_utf8_lossy(&b).into_owned())).unwrap_or_default();
    Ok(Json(Detail { history: session_items(&session), conversation, run }))
}

/// A Conversation's history from its Pi session file (docs/session-format.md): messages in order, and tool calls, which are content blocks of an assistant
/// message with their results in separate `toolResult` messages. The fake Pi of the tests writes the message flat rather than nested; both are read. Other
/// entries (the session header, usage, custom state) are skipped.
/// ponytail: the file as written, without following its branch tree or compaction; add that when an Agent edits its own history.
fn session_items(session: &str) -> Vec<Item> {
    let (mut items, mut calls) = (Vec::new(), HashMap::new());
    for entry in session.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        if entry["type"] != "message" {
            continue;
        }
        let message = if entry["message"].is_object() { &entry["message"] } else { &entry };
        let role = message["role"].as_str().unwrap_or("");
        let blocks: &[Value] = message["content"].as_array().map_or(&[], |b| b.as_slice());
        let text = match &message["content"] {
            Value::String(s) => s.clone(),
            _ => blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
        };
        match role {
            "user" | "assistant" => {
                if !text.is_empty() {
                    items.push(Item::Message { role: role.into(), text });
                }
                for call in blocks.iter().filter(|b| b["type"] == "toolCall") {
                    calls.insert(call["id"].as_str().unwrap_or_default().to_string(), items.len());
                    items.push(Item::ToolCall {
                        id: call["id"].as_str().unwrap_or_default().into(),
                        name: call["name"].as_str().unwrap_or_default().into(),
                        args: call["arguments"].clone(),
                        result: None,
                        is_error: false,
                    });
                }
            }
            // What the tool returned belongs to the call that made it.
            "toolResult" => {
                let at = calls.get(message["toolCallId"].as_str().unwrap_or_default()).copied();
                if let Some(Item::ToolCall { result, is_error, .. }) = at.and_then(|i| items.get_mut(i)) {
                    *result = Some(if text.is_empty() { message["content"].to_string() } else { text });
                    *is_error = message["isError"].as_bool().unwrap_or(false);
                }
            }
            _ => {}
        }
    }
    items
}

#[derive(Deserialize)]
struct Message {
    text: String,
}

async fn message(State(s): State<Chats>, Path(id): Path<i64>, Json(req): Json<Message>) -> Result<(StatusCode, Json<Value>), Failure> {
    let agent: String = sqlx::query_scalar("select agent from conversations where id = $1").bind(id).fetch_optional(&s.db).await.map_err(ise)?
        .ok_or((StatusCode::NOT_FOUND, format!("no Conversation {id}")))?;
    check(&s, &agent).await?;
    // The list's title (the first message) and its last activity, which a message to a waiting Chat Run also moves.
    sqlx::query("update conversations set title = coalesce(title, left($2, 80)), updated_at = now() where id = $1").bind(id).bind(&req.text).execute(&s.db).await.map_err(ise)?;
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

#[derive(Serialize, sqlx::FromRow)]
struct Open {
    #[serde(flatten)]
    #[sqlx(flatten)]
    question: Question,
    conversation: i64,
    agent: String,
}

/// Every pending question of every Conversation, newest first: the same rows as `questions`, from the `questions` table, so no session file is read. Only live
/// Runs are asked of, a few at once (`runs_state_id`), each joined to its questions by their key.
async fn open_questions(State(db): State<PgPool>) -> Result<Json<Vec<Open>>, Failure> {
    sqlx::query_as("select q.run, q.id, q.kind, q.title, q.options, r.conversation, r.agent from questions q join runs r on r.id = q.run
                    where r.conversation is not null and q.answer is null and r.state in ('starting', 'running') order by q.asked_at desc, q.run desc, q.id")
        .fetch_all(&db).await.map(Json).map_err(ise)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// `GET /api/questions`: the open questions of every Conversation (six here, more than the four the prototype looked at), each with its Conversation and Agent, newest first;
    /// an answered one and one whose Run is over are left out.
    #[tokio::test]
    async fn open_questions_cover_every_conversation_and_leave_out_answered_ones() {
        let (db, _pg) = crate::testdb::migrated().await;
        let mut asked = Vec::new(); // (Conversation, question id), in the order asked
        for n in 1..=6 {
            let agent = if n % 2 == 0 { "b" } else { "a" };
            let conversation: i64 = sqlx::query_scalar("insert into conversations (agent) values ($1) returning id").bind(agent).fetch_one(&db).await.unwrap();
            let run: i64 = sqlx::query_scalar("insert into runs (agent, workspace_user, state, conversation) values ($1, 'pool1', 'running', $2) returning id").bind(agent).bind(conversation).fetch_one(&db).await.unwrap();
            let answer = (n == 3).then_some(r#"{"confirmed":true}"#);
            sqlx::query("insert into questions (run, id, kind, title, answer, asked_at) values ($1, $2, 'confirm', $3, $4, now() + $5 * interval '1 second')")
                .bind(run).bind(format!("q{n}")).bind(format!("Question {n}?")).bind(answer).bind(n).execute(&db).await.unwrap();
            if n != 3 {
                asked.push((conversation, format!("q{n}"), agent));
            }
        }
        // Conversation 1 asks again and its Run ends: that one is no longer open.
        let over: i64 = sqlx::query_scalar("insert into runs (agent, workspace_user, state, conversation) values ('a', 'pool1', 'succeeded', $1) returning id").bind(asked[0].0).fetch_one(&db).await.unwrap();
        sqlx::query("insert into questions (run, id, kind, title) values ($1, 'old', 'text', 'Gone?')").bind(over).execute(&db).await.unwrap();
        let got: Vec<(i64, String, String)> = open_questions(State(db.clone())).await.unwrap().0.into_iter().map(|q| (q.conversation, q.question.id, q.agent)).collect();
        let want: Vec<_> = asked.into_iter().rev().map(|(c, id, a)| (c, id, a.to_string())).collect();
        assert_eq!(got, want);
        assert_eq!(got.len(), 5);
    }

    /// A real Pi session's lines (docs/session-format.md) and the fake Pi's flatter one: the messages in order, each tool call with its result, the rest skipped.
    #[test]
    fn a_session_becomes_the_chat_items_it_holds() {
        let session = [
            r#"{"type":"session","version":3,"id":"s","cwd":"/workspace"}"#,
            r#"{"type":"message","id":"a","message":{"role":"user","content":"hello"}}"#,
            r#"{"type":"message","id":"b","message":{"role":"assistant","content":[{"type":"text","text":"running it"},{"type":"toolCall","id":"c1","name":"bash","arguments":{"command":"id"}}]}}"#,
            r#"{"type":"message","id":"c","message":{"role":"toolResult","toolCallId":"c1","toolName":"bash","content":[{"type":"text","text":"root"}],"isError":false}}"#,
            r#"{"type":"usage","kind":"cache_warm","usage":{"totalTokens":5}}"#,
            r#"{"type":"message","role":"user","content":"flat, as the fake Pi writes it"}"#,
            "not json",
        ]
        .join("\n");
        assert_eq!(session_items(&session), vec![
            Item::Message { role: "user".into(), text: "hello".into() },
            Item::Message { role: "assistant".into(), text: "running it".into() },
            Item::ToolCall { id: "c1".into(), name: "bash".into(), args: serde_json::json!({"command":"id"}), result: Some("root".into()), is_error: false },
            Item::Message { role: "user".into(), text: "flat, as the fake Pi writes it".into() },
        ]);
        assert_eq!(session_items(""), []);
    }
}
