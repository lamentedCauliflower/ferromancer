//! `GET /api/runs`: the Run list for the UI, newest first, filtered and paged by the database.
//! `GET /api/runs/{id}`: one Run with its transcript, parsed from the session file the row records.
use axum::{extract::{Path, Query, State}, http::StatusCode, Json};
use ferromancer::pi::{Record, Usage};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use std::collections::HashMap;

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 200;

#[derive(Deserialize)]
pub struct Filters {
    agent: Option<String>,
    state: Option<String>,
    repo: Option<String>,
    trigger: Option<String>,
    /// Keyset cursor: only Runs with a smaller id, i.e. the previous page's `next`.
    before: Option<i64>,
    limit: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Run {
    id: i64,
    agent: String,
    state: String,
    /// What started it (`issue`); null for Runs started by hand.
    trigger: Option<String>,
    repo: Option<String>,
    issue: Option<i64>,
    /// RFC 3339, UTC.
    started_at: String,
    ended_at: Option<String>,
    exit_reason: Option<String>,
}

const COLUMNS: &str = r#"id, agent, state, trigger, repo, issue,
    to_char(started_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as started_at,
    to_char(ended_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') as ended_at,
    exit_reason"#;

#[derive(Serialize)]
pub struct Page {
    runs: Vec<Run>,
    /// Pass as `before` for the next page; null on the last one.
    next: Option<i64>,
}

/// Ids grow with start time, so the primary key is the sort and the cursor: a page costs the same however deep it is.
/// ponytail: a filter that matches few Runs scans the key backwards; add an index on (agent, id) etc. when that is slow.
pub async fn list(State(db): State<PgPool>, Query(f): Query<Filters>) -> Result<Json<Page>, (StatusCode, String)> {
    let limit = f.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let mut runs: Vec<Run> = sqlx::query_as(&format!(
        "select {COLUMNS} from runs
         where ($1::text is null or agent = $1) and ($2::text is null or state = $2) and ($3::text is null or repo = $3)
           and ($4::text is null or trigger = $4) and ($5::bigint is null or id < $5)
         order by id desc limit $6"
    ))
    .bind(f.agent).bind(f.state).bind(f.repo).bind(f.trigger).bind(f.before).bind(limit + 1) // one more says whether there is a next page
    .fetch_all(&db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let more = runs.len() as i64 > limit;
    runs.truncate(limit as usize);
    let next = runs.last().map(|r| r.id).filter(|_| more);
    Ok(Json(Page { runs, next }))
}

/// One step of a transcript, in session-file order.
#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    Message { role: String, text: String },
    /// `result` is null until the tool has finished.
    ToolCall { id: String, name: String, args: Value, result: Option<String>, is_error: bool },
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
}

/// Messages and tool calls of a session file, plus its summed usage. Lines that are not a known event are skipped.
/// ponytail: reads the whole file; stream it or page the transcript once Runs get long enough to matter.
fn parse(session: &str) -> (Vec<Item>, Option<(u64, f64)>) {
    let (mut items, mut calls, mut usage) = (Vec::new(), HashMap::new(), None);
    for record in session.lines().filter_map(|l| serde_json::from_str::<Record>(l).ok()) {
        match record {
            Record::MessageEnd { message } => {
                if let Some(u) = message.get("usage").and_then(|u| serde_json::from_value::<Usage>(u.clone()).ok()) {
                    let (t, c) = usage.get_or_insert((0, 0.0));
                    *t += u.total_tokens;
                    *c += u.cost.total;
                }
                // Tool results have a role of their own; the tool calls already carry them.
                let role = message["role"].as_str().unwrap_or("");
                let text = match &message["content"] {
                    Value::String(s) => s.clone(),
                    Value::Array(blocks) => blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
                    _ => String::new(),
                };
                if (role == "user" || role == "assistant") && !text.is_empty() {
                    items.push(Item::Message { role: role.into(), text });
                }
            }
            Record::ToolExecutionStart { tool_call_id, tool_name, args } => {
                calls.insert(tool_call_id.clone(), items.len());
                items.push(Item::ToolCall { id: tool_call_id, name: tool_name, args, result: None, is_error: false });
            }
            Record::ToolExecutionEnd { tool_call_id, result: out, is_error: failed, .. } => {
                if let Some(Item::ToolCall { result, is_error, .. }) = calls.get(&tool_call_id).and_then(|&i| items.get_mut(i)) {
                    let text: Vec<_> = out["content"].as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect();
                    *result = Some(if text.is_empty() { out.to_string() } else { text.join("\n") });
                    *is_error = failed;
                }
            }
            _ => {}
        }
    }
    (items, usage)
}

pub async fn detail(State(db): State<PgPool>, Path(id): Path<i64>) -> Result<Json<Detail>, (StatusCode, String)> {
    let fail = |e: sqlx::Error| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    let run: Run = sqlx::query_as(&format!("select {COLUMNS} from runs where id = $1")).bind(id).fetch_optional(&db).await.map_err(fail)?
        .ok_or((StatusCode::NOT_FOUND, format!("no Run {id}")))?;
    // Only the path the row recorded is ever read.
    let file: Option<String> = sqlx::query_scalar("select session_file from runs where id = $1").bind(id).fetch_one(&db).await.map_err(fail)?;
    let session = match file {
        Some(f) => tokio::fs::read(f).await.ok().map(|b| String::from_utf8_lossy(&b).into_owned()),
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
        run,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
