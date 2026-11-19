//! `GET /api/runs`: the Run list for the UI, newest first, filtered and paged by the database.
use axum::{extract::{Query, State}, http::StatusCode, Json};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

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
    const ISO: &str = r#"'YYYY-MM-DD"T"HH24:MI:SS"Z"'"#;
    let mut runs: Vec<Run> = sqlx::query_as(&format!(
        "select id, agent, state, trigger, repo, issue,
                to_char(started_at at time zone 'UTC', {ISO}) as started_at,
                to_char(ended_at at time zone 'UTC', {ISO}) as ended_at,
                exit_reason
         from runs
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
