//! `GET /api/agents`: every Agent with its summary.
//! `GET /api/agents/{name}`: one Agent with its limits, today's spend and recent Runs.
use crate::{provision::{Agent, Config}, runs::{self, Filters, Run}, supervisor::spent_today};
use axum::{extract::{Path, Query, State}, http::StatusCode, routing::get, Json, Router};
use serde::Serialize;
use sqlx::PgPool;
use std::{collections::HashMap, sync::Arc};

type Failure = (StatusCode, String);

#[derive(Clone)]
struct Agents {
    db: PgPool,
    cfg: Arc<Config>,
}

pub fn router(db: PgPool, cfg: Arc<Config>) -> Router {
    Router::new().route("/api/agents", get(list)).route("/api/agents/{name}", get(detail)).with_state(Agents { db, cfg })
}

fn ise(e: impl std::fmt::Display) -> Failure {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

/// What provisioning and the cost cap recorded in `agents_state`.
#[derive(sqlx::FromRow)]
struct Health {
    agent: String,
    healthy: bool,
    reason: Option<String>,
    /// RFC 3339, UTC; kept after the pause has lifted, so `paused` is the live answer.
    paused_until: Option<String>,
    paused: bool,
}

#[derive(Serialize)]
struct Summary {
    name: String,
    role: String,
    description: String,
    reports_to: Option<String>,
    model: String,
    chatable: bool,
    healthy: bool,
    /// Why it is unhealthy.
    reason: Option<String>,
    paused: bool,
    paused_until: Option<String>,
}

fn summary(name: &str, a: &Agent, h: Option<Health>) -> Summary {
    // No row yet: provisioning has not reached this Agent.
    let (healthy, reason, paused, paused_until) = h.map_or((false, Some("not provisioned yet".into()), false, None), |h| (h.healthy, h.reason, h.paused, h.paused_until));
    Summary { name: name.into(), role: a.role.clone(), description: a.description.clone(), reports_to: a.reports_to.clone(), model: a.model.clone(), chatable: a.chat.enable, healthy, reason, paused, paused_until }
}

async fn health(db: &PgPool) -> Result<HashMap<String, Health>, Failure> {
    let rows: Vec<Health> = sqlx::query_as(
        "select agent, healthy, reason, to_char(paused_until at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') as paused_until, coalesce(paused_until > now(), false) as paused from agents_state",
    )
    .fetch_all(db)
    .await
    .map_err(ise)?;
    Ok(rows.into_iter().map(|h| (h.agent.clone(), h)).collect())
}

async fn list(State(s): State<Agents>) -> Result<Json<Vec<Summary>>, Failure> {
    let mut health = health(&s.db).await?;
    Ok(Json(s.cfg.agents().iter().map(|(n, a)| summary(n, a, health.remove(n))).collect()))
}

#[derive(Serialize)]
struct Limits {
    /// USD per UTC day; null is no cap.
    daily_cost_cap: Option<f64>,
    /// Seconds a Run may last before it is killed and recorded as timed_out.
    run_timeout: u64,
    /// Most Runs of the Agent at once, Task and Chat Runs together; null is no cap of its own (the global one still holds).
    max_concurrent_runs: Option<usize>,
}

#[derive(Serialize)]
struct Detail {
    #[serde(flatten)]
    agent: Summary,
    limits: Limits,
    /// USD the Agent's Runs have cost today (UTC), the figure the cap is checked against.
    spent_today: f64,
    /// Newest first; `GET /api/runs?agent=` has the rest.
    runs: Vec<Run>,
}

const RECENT_RUNS: i64 = 10;

async fn detail(State(s): State<Agents>, Path(name): Path<String>) -> Result<Json<Detail>, Failure> {
    let a = s.cfg.agents().get(&name).ok_or((StatusCode::NOT_FOUND, format!("no Agent named {name}")))?;
    let h = health(&s.db).await?.remove(&name);
    let mut filters = Filters::default();
    (filters.agent, filters.limit) = (Some(name.clone()), Some(RECENT_RUNS));
    let runs = runs::list(State(s.db.clone()), Query(filters)).await?.0.runs;
    Ok(Json(Detail {
        limits: Limits { daily_cost_cap: a.daily_cost_cap, run_timeout: a.run_timeout, max_concurrent_runs: a.max_concurrent_runs },
        spent_today: spent_today(&s.db, &name).await.map_err(ise)?,
        agent: summary(&name, a, h),
        runs,
    }))
}
