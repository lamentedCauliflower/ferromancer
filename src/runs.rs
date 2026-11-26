//! `GET /api/runs`: the Run list for the UI, newest first, filtered and paged by the database.
//! `GET /api/runs/{id}`: one Run with its transcript, parsed from the session file the row records.
//! `GET /api/runs/{id}/events`: the same transcript as SSE while the Run is live.
//! `POST /api/runs/{id}/cancel`: stops a starting or running Run; answers once it is recorded as cancelled.
use axum::{extract::{Path, Query, State}, http::{HeaderMap, StatusCode}, response::{sse::{Event, KeepAlive, Sse}, IntoResponse}, Json};
use ferromancer::pi::Record;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, Postgres, QueryBuilder};
use std::{collections::HashMap, convert::Infallible, time::Duration};
use tokio_stream::wrappers::ReceiverStream;

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 200;

#[derive(Deserialize, Default)]
pub struct Filters {
    pub(crate) agent: Option<String>,
    state: Option<String>,
    repo: Option<String>,
    trigger: Option<String>,
    /// The issue or pull request number, with `repo` the item (`repo#N`).
    issue: Option<i64>,
    /// `true`: Task Runs only, without the Chat Runs (those that serve a Conversation).
    pub(crate) task: Option<bool>,
    /// Keyset cursor: only Runs with a smaller id, i.e. the previous page's `next`.
    before: Option<i64>,
    pub(crate) limit: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Run {
    id: i64,
    agent: String,
    state: String,
    /// What started it (`issue`, `chat`); null for Runs started by hand.
    trigger: Option<String>,
    repo: Option<String>,
    issue: Option<i64>,
    /// RFC 3339, UTC.
    started_at: String,
    ended_at: Option<String>,
    exit_reason: Option<String>,
    /// The Conversation a Chat Run serves; null for a Task Run.
    conversation: Option<i64>,
}

const COLUMNS: &str = r#"id, agent, state, trigger, repo, issue, conversation,
    to_char(started_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as started_at,
    to_char(ended_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as ended_at,
    exit_reason"#;

#[derive(Serialize)]
pub struct Page {
    pub(crate) runs: Vec<Run>,
    /// Pass as `before` for the next page; null on the last one.
    next: Option<i64>,
}

/// The query, with a condition only for each filter given, so its plan never has to cover the ones that are not (a prepared statement's cached plan with
/// `$1 is null or agent = $1` could not use an index).
fn list_query(f: &Filters, limit: i64) -> QueryBuilder<'_, Postgres> {
    let mut q = QueryBuilder::new(format!("select {COLUMNS} from runs where true"));
    for (column, value) in [("agent", &f.agent), ("state", &f.state), ("repo", &f.repo), ("trigger", &f.trigger)] {
        if let Some(v) = value {
            q.push(format!(" and {column} = ")).push_bind(v);
        }
    }
    if let Some(issue) = f.issue {
        q.push(" and issue = ").push_bind(issue);
    }
    if f.task == Some(true) {
        q.push(" and conversation is null");
    }
    if let Some(before) = f.before {
        q.push(" and id < ").push_bind(before);
    }
    q.push(" order by id desc limit ").push_bind(limit + 1); // one more says whether there is a next page
    q
}

/// Ids grow with start time, so the primary key is the sort and the cursor: a page costs the same however deep it is. Each filter has an index on (column, id)
/// (migration 14), so one that matches few Runs reads only them; several at once use whichever is cheapest.
pub async fn list(State(db): State<PgPool>, Query(f): Query<Filters>) -> Result<Json<Page>, (StatusCode, String)> {
    let limit = f.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let mut runs: Vec<Run> = list_query(&f, limit).build_query_as().fetch_all(&db).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let more = runs.len() as i64 > limit;
    runs.truncate(limit as usize);
    let next = runs.last().map(|r| r.id).filter(|_| more);
    Ok(Json(Page { runs, next }))
}

/// One step of a transcript, in session-file order.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    Message { role: String, text: String },
    /// `result` is null until the tool has finished.
    ToolCall { id: String, name: String, args: Value, result: Option<String>, is_error: bool },
    /// A question the Agent asked the Operator (`ask_operator`). `id` goes in the answer's URL (`POST /api/conversations/{id}/questions/{id}/answer`);
    /// `kind` is `choice` (one of `options`), `text` or `confirm`; `answer` is null until answered, then what the answer's body was.
    Question { id: String, kind: String, title: String, options: Vec<String>, answer: Option<Value> },
}

#[derive(Serialize)]
pub struct Detail {
    #[serde(flatten)]
    run: Run,
    /// Link to the Gitea item the Run handled; null for Runs started by hand.
    item_url: Option<String>,
    /// Summed over the assistant messages that report usage; null when none does.
    tokens: Option<u64>,
    cost: Option<f64>,
    /// Null when the session file is gone (`transcript_expired`) or not written yet.
    transcript: Option<Vec<Item>>,
    transcript_expired: bool,
    /// The retention period (`runRetentionDays`), for the notice.
    retention_days: u32,
}

/// Messages and tool calls of a session file, plus its summed usage. Lines that are not a known event are skipped.
/// ponytail: reads the whole file; stream it or page the transcript once Runs get long enough to matter.
pub(crate) fn parse(session: &str) -> (Vec<Item>, Option<(u64, f64)>) {
    parse_with(session, |_, _, _| {})
}

/// `parse`, also telling `changed(line, index, item)` which 1-based line created or changed the item at `index`; an
/// assistant message that is still arriving is one item, changed (with its text so far) by every text delta.
fn parse_with(session: &str, mut changed: impl FnMut(usize, usize, &Item)) -> (Vec<Item>, Option<(u64, f64)>) {
    // `partial` is the assistant message still arriving: its text grows with each delta and its end replaces it.
    let (mut items, mut calls, mut usage, mut partial) = (Vec::new(), HashMap::new(), None, None::<usize>);
    for (line, record) in session.lines().enumerate().filter_map(|(n, l)| Some((n + 1, serde_json::from_str::<Record>(l).ok()?))) {
        let before = items.len();
        let mut touched = None;
        if let Some(u) = record.usage() {
            let (t, c) = usage.get_or_insert((0, 0.0));
            *t += u.total_tokens;
            *c += u.cost.total;
        }
        if let Some((id, kind, title, options)) = record.question() {
            calls.insert(id.to_string(), items.len());
            items.push(Item::Question { id: id.into(), kind: kind.into(), title: title.into(), options: options.to_vec(), answer: None });
            touched = Some(before);
        }
        match record {
            Record::MessageEnd { message } => {
                // Tool results have a role of their own; the tool calls already carry them.
                let role = message["role"].as_str().unwrap_or("");
                let text = match &message["content"] {
                    Value::String(s) => s.clone(),
                    Value::Array(blocks) => blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
                    _ => String::new(),
                };
                let open = if role == "assistant" { partial.take() } else { None };
                if (role == "user" || role == "assistant") && !text.is_empty() {
                    let message = Item::Message { role: role.into(), text };
                    match open {
                        Some(at) => items[at] = message,
                        None => items.push(message),
                    }
                    touched = Some(open.unwrap_or(before));
                }
            }
            Record::MessageUpdate { assistant_message_event: e, .. } if e["type"] == "text_delta" => {
                let delta = e["delta"].as_str().unwrap_or("");
                if let Some(Item::Message { text, .. }) = partial.and_then(|i| items.get_mut(i)) {
                    text.push_str(delta);
                } else {
                    partial = Some(before);
                    items.push(Item::Message { role: "assistant".into(), text: delta.into() });
                }
                touched = partial;
            }
            Record::ToolExecutionStart { tool_call_id, tool_name, args } => {
                calls.insert(tool_call_id.clone(), items.len());
                items.push(Item::ToolCall { id: tool_call_id, name: tool_name, args, result: None, is_error: false });
                touched = Some(before);
            }
            Record::ToolExecutionEnd { tool_call_id, result: out, is_error: failed, .. } => {
                let at = calls.get(&tool_call_id).copied();
                if let Some(Item::ToolCall { result, is_error, .. }) = at.and_then(|i| items.get_mut(i)) {
                    touched = at;
                    let text: Vec<_> = out["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect();
                    *result = Some(if text.is_empty() { out.to_string() } else { text.join("\n") });
                    *is_error = failed;
                }
            }
            Record::ExtensionUiResponse { id, answer: given } => {
                let at = calls.get(&id).copied();
                if let Some(Item::Question { answer, .. }) = at.and_then(|i| items.get_mut(i)) {
                    touched = at;
                    *answer = serde_json::to_value(given).ok();
                }
            }
            _ => {}
        }
        if let Some(i) = touched {
            changed(line, i, &items[i]);
        }
    }
    (items, usage)
}

pub async fn detail(State((db, retention_days)): State<(PgPool, u32)>, Path(id): Path<i64>) -> Result<Json<Detail>, (StatusCode, String)> {
    let fail = |e: sqlx::Error| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    let run: Run = sqlx::query_as(&format!("select {COLUMNS} from runs where id = $1")).bind(id).fetch_optional(&db).await.map_err(fail)?
        .ok_or((StatusCode::NOT_FOUND, format!("no Run {id}")))?;
    // Only the path the row recorded is ever read.
    let file: Option<String> = sqlx::query_scalar("select session_file from runs where id = $1").bind(id).fetch_one(&db).await.map_err(fail)?;
    let session = match file {
        Some(f) => tokio::fs::read(f).await.ok().map(|b| crate::redact::redact(String::from_utf8_lossy(&b).into_owned())),
        None => None,
    };
    let (transcript, usage) = match session.as_deref().map(parse) {
        Some((items, usage)) => (Some(items), usage),
        None => (None, None),
    };
    Ok(Json(Detail {
        item_url: run.repo.as_ref().zip(run.issue).map(|(r, i)| format!("{}/gitea/{r}/issues/{i}", crate::auth::ferro_url())),
        tokens: usage.map(|u| u.0),
        cost: usage.map(|u| u.1),
        // A Run still starting has no file yet, which is not an expiry.
        transcript_expired: transcript.is_none() && run.ended_at.is_some(),
        transcript,
        retention_days,
        run,
    }))
}

/// Retention (ticket 36): deletes the session file of every Run that ended more than `days` days ago, and forgets its path so a pass looks only at the ones that
/// ended since. Run rows are kept forever, and the API then reports `transcript_expired`. Based on `ended_at`, so a live Run (null) is never touched. Only Runs' files:
/// a Conversation's own Pi session (`conversations/<id>/session.jsonl`) is its resume state, like Chat Memory, and is not covered. Returns how many files were dealt with.
/// ponytail: scans the Runs that still have a path, once an hour; add an index on `ended_at` if that ever hurts.
pub async fn expire(db: &PgPool, days: u32) -> sqlx::Result<usize> {
    let due: Vec<(i64, String)> = sqlx::query_as("select id, session_file from runs where session_file is not null and ended_at < now() - make_interval(days => $1)")
        .bind(days as i32).fetch_all(db).await?;
    let mut gone = Vec::new();
    for (id, file) in due {
        match tokio::fs::remove_file(&file).await {
            Ok(()) => gone.push(id),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => gone.push(id), // never written (the Run failed first) or removed by hand
            Err(e) => eprintln!("removing the session file of run {id} failed: {e}"),
        }
    }
    sqlx::query("update runs set session_file = null where id = any($1)").bind(&gone).execute(db).await?;
    Ok(gone.len())
}

/// Cancel (ticket 42): the supervisor stops the Run's unit and records it `cancelled` (with the comment on its item, the progress mark and the Claim release
/// of the normal end), and this answers 200 with the state once that row is written. 404: no such Run; 409: it is not live, or ended some other way first.
/// A Run still live after the wait (a slow stop) is 202. A second cancel of a Run that is being cancelled joins the wait.
/// ponytail: polls the row every 100ms for 15s; the unit stop is bounded by TimeoutStopSec=5.
pub async fn cancel(State((db, supervisor)): State<(PgPool, std::sync::Arc<crate::supervisor::Supervisor>)>, Path(id): Path<i64>) -> Result<(StatusCode, Json<Value>), (StatusCode, String)> {
    let state = || async { sqlx::query_scalar::<_, String>("select state from runs where id = $1").bind(id).fetch_optional(&db).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())) };
    let live = |s: &str| s == "starting" || s == "running";
    let mut now = state().await?.ok_or((StatusCode::NOT_FOUND, format!("no Run {id}")))?;
    if !live(&now) {
        return Err((StatusCode::CONFLICT, format!("Run {id} is {now}")));
    }
    supervisor.cancel(id);
    for _ in 0..150 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        now = state().await?.unwrap_or(now);
        if !live(&now) {
            break;
        }
    }
    let status = match now.as_str() {
        "cancelled" => StatusCode::OK,
        _ if live(&now) => StatusCode::ACCEPTED,
        _ => return Err((StatusCode::CONFLICT, format!("Run {id} is {now}"))),
    };
    Ok((status, Json(serde_json::json!({ "state": now }))))
}

/// The changes made by the complete lines of `session` after line `after`, as (line, index, item). A line still
/// being written has no newline yet and waits for the next call.
fn since(session: &str, after: usize) -> Vec<(usize, usize, Item)> {
    let complete = session.rfind('\n').map_or("", |i| &session[..=i]);
    let mut out = Vec::new();
    parse_with(complete, |line, i, item| {
        if line > after {
            out.push((line, i, Item::clone(item)));
        }
    });
    out
}

/// SSE: one `item` event per change to the transcript (`{index, item}`, id = the session file's line number, so a
/// client upserts by index and a reconnect with `Last-Event-ID` repeats nothing), then `end` once the Run is over.
/// ponytail: a replay from the start sends every text delta's snapshot, so a long reply costs quadratic bytes; send only each index's last change per batch if that hurts.
/// ponytail: polls the file every 250ms and reparses it when it grew; tail from an offset or broadcast from the supervisor when Runs get long.
pub async fn events(State(db): State<PgPool>, Path(id): Path<i64>, headers: HeaderMap) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut after: usize = headers.get("last-event-id").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let row = "select state, session_file from runs where id = $1";
    let fail = |e: sqlx::Error| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    sqlx::query_as::<_, (String, Option<String>)>(row).bind(id).fetch_optional(&db).await.map_err(fail)?.ok_or((StatusCode::NOT_FOUND, format!("no Run {id}")))?;
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Event, Infallible>>(64);
    tokio::spawn(async move {
        let mut size = 0;
        loop {
            // The state first: a Run that is over by now has written everything the read below sees.
            let Ok((state, file)) = sqlx::query_as::<_, (String, Option<String>)>(row).bind(id).fetch_one(&db).await else { return };
            let text = match file {
                Some(f) => tokio::fs::read(f).await.map(|b| crate::redact::redact(String::from_utf8_lossy(&b).into_owned())).unwrap_or_default(),
                None => String::new(),
            };
            if text.len() != size {
                size = text.len();
                for (line, index, item) in since(&text, after) {
                    after = line;
                    let event = Event::default().event("item").id(line.to_string()).json_data(serde_json::json!({ "index": index, "item": item })).unwrap();
                    if tx.send(Ok(event)).await.is_err() {
                        return; // the client went away
                    }
                }
            }
            if state != "starting" && state != "running" {
                let _ = tx.send(Ok(Event::default().event("end").data(state))).await;
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    });
    // Nginx would otherwise buffer the stream until it ends.
    Ok(([("x-accel-buffering", "no")], Sse::new(ReceiverStream::new(rx)).keep_alive(KeepAlive::default())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With 100k Runs, each filter that matches few of them (`testdb::seed`) is served by its index, never by a scan of the table or the key.
    #[tokio::test]
    async fn each_filter_is_an_index_scan_with_100k_runs() {
        let (db, _pg) = crate::testdb::migrated().await;
        crate::testdb::seed(&db, 100_000).await;
        let mut conn = db.acquire().await.unwrap();
        let cases = [
            (Filters { agent: Some("rare".into()), ..Default::default() }, "runs_agent_id"),
            (Filters { state: Some("cancelled".into()), ..Default::default() }, "runs_state_id"),
            (Filters { repo: Some("o/rare".into()), ..Default::default() }, "runs_repo_id"),
            (Filters { trigger: Some("x".into()), ..Default::default() }, "runs_trigger_id"),
        ];
        for (f, index) in cases {
            // The server's own plan for the handler's statement, as the first executions of a prepared statement get it (the parameters' values count).
            sqlx::query(&format!("prepare p(text, bigint) as {}", list_query(&f, 50).sql())).execute(&mut *conn).await.unwrap();
            let value = f.agent.or(f.state).or(f.repo).or(f.trigger).unwrap();
            let plan: Vec<String> = sqlx::query_scalar(&format!("explain execute p('{value}', 51)")).fetch_all(&mut *conn).await.unwrap();
            sqlx::query("deallocate p").execute(&mut *conn).await.unwrap();
            let plan = plan.join("\n");
            eprintln!("{index}:\n{plan}");
            // An index scan, or a bitmap scan of the index and a sort of its few rows, when the planner finds that cheaper.
            assert!(plan.contains(&format!("Index Scan Backward using {index}")) || plan.contains(&format!("Bitmap Index Scan on {index}")), "{plan}");
            assert!(!plan.contains("Seq Scan") && !plan.contains("runs_pkey"), "{plan}");
        }
        // The handler's own query returns what it should: the rare agent's Runs, newest first, with the next page's cursor.
        let f = Filters { agent: Some("rare".into()), ..Default::default() };
        let runs: Vec<Run> = list_query(&f, 10).build_query_as().fetch_all(&db).await.unwrap();
        assert_eq!(runs.len(), 11);
        assert!(runs.iter().all(|r| r.agent == "rare") && runs.windows(2).all(|w| w[0].id > w[1].id));
    }

    /// `issue` (with `repo`: `--item repo#N`) narrows the list like the other filters and pages with `before`; `task` leaves out Chat Runs.
    #[tokio::test]
    async fn issue_filters_with_repo_before_and_the_other_filters() {
        let (db, _pg) = crate::testdb::migrated().await;
        let conversation: i64 = sqlx::query_scalar("insert into conversations (agent) values ('a') returning id").fetch_one(&db).await.unwrap();
        // (agent, state, repo, issue, conversation), in id order.
        let rows = [("a", "failed", "o/x", 5, None), ("b", "succeeded", "o/x", 5, None), ("a", "succeeded", "o/x", 6, None), ("a", "succeeded", "o/y", 5, None),
            ("a", "failed", "o/x", 5, None), ("a", "succeeded", "o/x", 5, None), ("a", "succeeded", "o/x", 5, Some(conversation))];
        let mut ids = Vec::new();
        for (agent, state, repo, issue, chat) in rows {
            ids.push(sqlx::query_scalar::<_, i64>("insert into runs (agent, workspace_user, state, repo, issue, trigger, conversation) values ($1, 'pool1', $2, $3, $4, 'issue', $5) returning id")
                .bind(agent).bind(state).bind(repo).bind(issue).bind(chat).fetch_one(&db).await.unwrap());
        }
        let got = |f: Filters| { let db = db.clone(); async move { let p = list(State(db), Query(f)).await.unwrap().0; (p.runs.iter().map(|r| r.id).collect::<Vec<_>>(), p.next) } };
        let item = || Filters { repo: Some("o/x".into()), issue: Some(5), ..Default::default() };
        // Newest first, the other repo's #5 and the other issue left out.
        assert_eq!(got(item()).await, (vec![ids[6], ids[5], ids[4], ids[1], ids[0]], None));
        // Paged with the cursor, beyond the first page.
        assert_eq!(got(Filters { limit: Some(2), ..item() }).await, (vec![ids[6], ids[5]], Some(ids[5])));
        assert_eq!(got(Filters { limit: Some(2), before: Some(ids[5]), ..item() }).await, (vec![ids[4], ids[1]], Some(ids[1])));
        assert_eq!(got(Filters { before: Some(ids[1]), ..item() }).await, (vec![ids[0]], None));
        // Together with the existing filters, and `task` without the Chat Run.
        assert_eq!(got(Filters { agent: Some("a".into()), state: Some("failed".into()), ..item() }).await.0, vec![ids[4], ids[0]]);
        assert_eq!(got(Filters { task: Some(true), ..item() }).await.0, vec![ids[5], ids[4], ids[1], ids[0]]);
        assert_eq!(got(Filters { issue: Some(6), ..Default::default() }).await.0, vec![ids[2]]);
    }

    /// `conversation` is on every list row and on the detail: null for a Task Run, the Conversation's id for a Chat Run.
    #[tokio::test]
    async fn runs_carry_their_conversation_in_the_list_and_the_detail() {
        let (db, _pg) = crate::testdb::migrated().await;
        let chat: i64 = sqlx::query_scalar("insert into conversations (agent) values ('a') returning id").fetch_one(&db).await.unwrap();
        let mut ids = Vec::new();
        for conversation in [None, Some(chat)] {
            ids.push(sqlx::query_scalar::<_, i64>("insert into runs (agent, workspace_user, state, conversation) values ('a', 'pool1', 'running', $1) returning id").bind(conversation).fetch_one(&db).await.unwrap());
        }
        let page = serde_json::to_value(list(State(db.clone()), Query(Filters::default())).await.unwrap().0).unwrap();
        let rows: Vec<_> = page["runs"].as_array().unwrap().iter().map(|r| (r["id"].clone(), r.get("conversation").cloned())).collect();
        assert_eq!(rows, [(ids[1].into(), Some(chat.into())), (ids[0].into(), Some(Value::Null))]);
        for (id, expected) in [(ids[0], Value::Null), (ids[1], chat.into())] {
            let run = serde_json::to_value(detail(State((db.clone(), 30)), Path(id)).await.unwrap().0).unwrap();
            assert_eq!(run.get("conversation"), Some(&expected), "Run {id}");
        }
    }

    /// Only Runs that ended more than the period ago lose their file (a minute either side of the boundary), a live Run's stays however old it is, and every row stays.
    #[tokio::test]
    async fn expire_removes_the_files_of_runs_ended_before_the_period() {
        let (db, _pg) = crate::testdb::migrated().await;
        let dir = std::env::temp_dir().join(format!("ferro-expire-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut ids = Vec::new();
        // (ended, started): ended just over 30 days ago, just under, not ended (started long ago), and one that failed before it had a file.
        for (name, ended) in [("over", Some("30 days 1 minute")), ("under", Some("29 days 23 hours 59 minutes")), ("live", None), ("nofile", Some("40 days"))] {
            let file = dir.join(name);
            if name != "nofile" {
                std::fs::write(&file, "x").unwrap();
            }
            let id: i64 = sqlx::query_scalar("insert into runs (agent, workspace_user, state, started_at, ended_at, session_file) values ('a', 'pool1', $1, now() - interval '90 days', now() - $2::interval, $3) returning id")
                .bind(if ended.is_some() { "succeeded" } else { "running" }).bind(ended).bind(file.to_str()).fetch_one(&db).await.unwrap();
            ids.push(id);
        }
        assert_eq!(expire(&db, 30).await.unwrap(), 2);
        let left: Vec<_> = ["over", "under", "live", "nofile"].iter().map(|n| dir.join(n).exists()).collect();
        assert_eq!(left, [false, true, true, false]);
        let rows: Vec<(i64, bool)> = sqlx::query_as("select id, session_file is null from runs order by id").fetch_all(&db).await.unwrap();
        assert_eq!(rows, [(ids[0], true), (ids[1], false), (ids[2], false), (ids[3], true)]);
        assert_eq!(expire(&db, 30).await.unwrap(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parses_messages_tool_calls_and_usage_and_skips_the_rest() {
        let usage = r#""usage":{"input":10,"output":5,"totalTokens":15,"cost":{"total":0.001}}"#;
        let session = [
            r#"{"type":"agent_start"}"#,
            r#"{"type":"brand_new_event","x":1}"#,
            "not json at all",
            r#"{"type":"message_end","message":{"role":"user","content":"go"}}"#,
            &format!(r#"{{"type":"message_end","message":{{"role":"assistant","content":[{{"type":"toolCall","id":"c0","name":"bash","arguments":{{}}}}],{usage}}}}}"#),
            r#"{"type":"tool_execution_start","toolCallId":"c0","toolName":"bash","args":{"command":"id"}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"c0","toolName":"bash","result":{"content":[{"type":"text","text":"root"}]},"isError":false}"#,
            r#"{"type":"message_end","message":{"role":"toolResult","content":[{"type":"text","text":"root"}]}}"#,
            &format!(r#"{{"type":"message_end","message":{{"role":"assistant","content":[{{"type":"text","text":"done"}}],{usage}}}}}"#),
        ]
        .join("\n");
        let (items, usage) = parse(&session);
        assert_eq!(items, vec![
            Item::Message { role: "user".into(), text: "go".into() },
            Item::ToolCall { id: "c0".into(), name: "bash".into(), args: serde_json::json!({"command":"id"}), result: Some("root".into()), is_error: false },
            Item::Message { role: "assistant".into(), text: "done".into() },
        ]);
        let (tokens, cost) = usage.unwrap();
        assert_eq!((tokens, (cost * 1000.0).round()), (30, 2.0));
        assert_eq!(parse("{\"type\":\"agent_end\"}").1, None);
    }

    #[test]
    fn text_deltas_grow_one_message_which_its_end_replaces() {
        let session = [
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"thinking_delta","delta":"hm"}}"#,
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"text_delta","delta":"Hel"}}"#,
            r#"{"type":"message_update","usage":{},"assistantMessageEvent":{"type":"text_delta","delta":"lo"}}"#,
        ]
        .join("\n");
        let text = |items: Vec<Item>| items.into_iter().map(|i| match i { Item::Message { text, .. } => text, _ => String::new() }).collect::<Vec<_>>();
        assert_eq!(text(parse(&session).0), ["Hello"]);
        let seen: Vec<_> = since(&format!("{session}\n"), 0).into_iter().map(|(l, i, item)| (l, i, text(vec![item])[0].clone())).collect();
        assert_eq!(seen, [(2, 0, "Hel".into()), (3, 0, "Hello".into())], "each delta is a snapshot of the same item");
        let done = format!("{session}\n{}", r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"text","text":"Hello!"}]}}"#);
        assert_eq!(text(parse(&done).0), ["Hello!"], "the end replaces the partial one, not a second message");
    }

    #[test]
    fn a_question_is_one_item_which_its_answer_fills_in() {
        let ask = r#"{"type":"extension_ui_request","id":"q1","method":"select","title":"Which?","options":["a","b"]}"#;
        let note = r#"{"type":"extension_ui_request","id":"n1","method":"notify","message":"hi"}"#;
        let reply = r#"{"type":"extension_ui_response","id":"q1","value":"b"}"#;
        let (items, _) = parse(&[note, ask].join("\n"));
        let question = |answer| Item::Question { id: "q1".into(), kind: "choice".into(), title: "Which?".into(), options: vec!["a".into(), "b".into()], answer };
        assert_eq!(items, [question(None)], "a notification is no question");
        let all = [note, ask, reply].join("\n");
        assert_eq!(parse(&all).0, [question(Some(serde_json::json!({"value": "b"})))]);
        assert_eq!(since(&format!("{all}\n"), 2).into_iter().map(|(l, i, _)| (l, i)).collect::<Vec<_>>(), [(3, 0)], "the answer changes the same item");
    }

    #[test]
    fn since_resumes_after_a_line_and_waits_for_a_whole_one() {
        let start = r#"{"type":"tool_execution_start","toolCallId":"c0","toolName":"bash","args":{}}"#;
        let end = r#"{"type":"tool_execution_end","toolCallId":"c0","toolName":"bash","result":{"content":[{"type":"text","text":"ok"}]},"isError":false}"#;
        let msg = r#"{"type":"message_end","message":{"role":"user","content":"go"}}"#;
        let session = format!("{{\"type\":\"agent_start\"}}\n{start}\n{end}\n{msg}\n{msg}");
        let lines: Vec<_> = since(&session, 0).iter().map(|(l, i, _)| (*l, *i)).collect();
        assert_eq!(lines, vec![(2, 0), (3, 0), (4, 1)], "the unfinished last line is not there yet");
        assert_eq!(since(&session, 2).len(), 2);
        assert!(since(&session, 4).is_empty());
        assert_eq!(since(&format!("{session}\n"), 4).len(), 1);
    }
}
