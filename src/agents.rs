//! `GET /api/agents`: every Agent with its summary.
//! `GET /api/agents/{name}`: one Agent with its limits, today's spend and recent Runs.
//! `POST /api/agents/{name}/unpause` (ticket 44): the Operator lifts the cost cap's pause.
//! `GET`/`PUT /api/agents/{name}/memory` (ticket 58): the Operator's view and editor of a chatable Agent's Chat Memory.
use crate::{auth::Login, memory, provision::{Agent, Config}, runs::{self, Filters, Run}, supervisor::{cap_spent, spent_today, SPENT_TODAY}};
use axum::{extract::{Path, Query, State}, http::StatusCode, routing::{get, post}, Extension, Json, Router};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::sync::Notify;

type Failure = (StatusCode, String);

#[derive(Clone)]
struct Agents {
    db: PgPool,
    cfg: Arc<Config>,
    /// Wakes the sweep, so what the unpause made Runnable starts now.
    wake: Arc<Notify>,
    /// Where the Chat Memory files are (`memory`), which a Chat Run also reads.
    memory_dir: PathBuf,
}

pub fn router(db: PgPool, cfg: Arc<Config>, wake: Arc<Notify>, memory_dir: PathBuf) -> Router {
    Router::new()
        .route("/api/agents", get(list))
        .route("/api/agents/{name}", get(detail))
        .route("/api/agents/{name}/unpause", post(unpause))
        .route("/api/agents/{name}/memory", get(read_memory).put(save_memory))
        .with_state(Agents { db, cfg, wake, memory_dir })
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
    title: Option<String>,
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
    Summary { name: name.into(), role: a.role.clone(), description: a.description.clone(), reports_to: a.reports_to.clone(), title: a.title.clone(), model: a.model.clone(), chatable: a.chat.enable, healthy, reason, paused, paused_until }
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
    /// The part of it the cap counts: spend since the last unpause today (all of it if none).
    cap_spent: f64,
    /// The Operator's latest unpause: who and when (RFC 3339, UTC).
    last_unpause: Option<LastUnpause>,
    /// Task Runs, newest first; `GET /api/runs?agent=` has the rest.
    runs: Vec<Run>,
}

#[derive(Serialize, sqlx::FromRow)]
struct LastUnpause {
    by: String,
    at: String,
}

const RECENT_RUNS: i64 = 10;

async fn detail(State(s): State<Agents>, Path(name): Path<String>) -> Result<Json<Detail>, Failure> {
    let a = s.cfg.agents().get(&name).ok_or((StatusCode::NOT_FOUND, format!("no Agent named {name}")))?;
    let h = health(&s.db).await?.remove(&name);
    let mut filters = Filters::default();
    (filters.agent, filters.limit, filters.task) = (Some(name.clone()), Some(RECENT_RUNS), Some(true));
    let runs = runs::list(State(s.db.clone()), Query(filters)).await?.0.runs;
    Ok(Json(Detail {
        limits: Limits { daily_cost_cap: a.daily_cost_cap, run_timeout: a.run_timeout, max_concurrent_runs: a.max_concurrent_runs },
        spent_today: spent_today(&s.db, &name).await.map_err(ise)?,
        cap_spent: cap_spent(&s.db, &name).await.map_err(ise)?,
        last_unpause: sqlx::query_as("select actor as by, to_char(at at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') as at from agent_actions where agent = $1 and action = 'unpause' order by id desc limit 1")
            .bind(&name).fetch_optional(&s.db).await.map_err(ise)?,
        agent: summary(&name, a, h),
        runs,
    }))
}

/// Only a chatable Agent has Chat Memory: 404 for no such Agent, 422 for one without Chat Runs.
fn chatable(s: &Agents, name: &str) -> Result<(), Failure> {
    let a = s.cfg.agents().get(name).ok_or((StatusCode::NOT_FOUND, format!("no Agent named {name}")))?;
    if !a.chat.enable {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, format!("{name} is not chatable")));
    }
    Ok(())
}

/// The memory as it stands, the cap (the editor counts against it) and who last wrote it: a Conversation of this Agent's Chat Runs, or the Operator.
async fn read_memory(State(s): State<Agents>, Path(name): Path<String>) -> Result<Json<serde_json::Value>, Failure> {
    chatable(&s, &name)?;
    Ok(Json(serde_json::json!({
        "content": memory::read(&s.memory_dir, &name),
        "max_bytes": memory::MAX_BYTES,
        "last_change": memory::last_change(&s.memory_dir, &name),
    })))
}

#[derive(Deserialize)]
struct MemoryBody {
    content: String,
}

/// Replaces the whole memory, as the Operator (the record says so). Over the cap is 413 with the same message the `memory` tool gets.
async fn save_memory(State(s): State<Agents>, Extension(Login(actor)): Extension<Login>, Path(name): Path<String>, Json(req): Json<MemoryBody>) -> Result<StatusCode, Failure> {
    chatable(&s, &name)?;
    memory::replace(&s.memory_dir, &name, &req.content, memory::Change::operator(&actor)).map_err(|e| (StatusCode::PAYLOAD_TOO_LARGE, e))?;
    Ok(StatusCode::NO_CONTENT)
}

/// Clears the pause and records it with the Operator's login from the session, in one statement. 404: no such Agent; 409: not paused.
/// The row notes today's spend (`SPENT_TODAY`), which `cap_spent` subtracts: unpausing lets the Agent spend a full cap again, the old spend not pausing it afresh.
async fn unpause(State(s): State<Agents>, Extension(Login(actor)): Extension<Login>, Path(name): Path<String>) -> Result<StatusCode, Failure> {
    if !s.cfg.has_agent(&name) {
        return Err((StatusCode::NOT_FOUND, format!("no Agent named {name}")));
    }
    if !unpaused(&s.db, &name, &actor).await.map_err(ise)? {
        return Err((StatusCode::CONFLICT, format!("{name} is not paused")));
    }
    s.wake.notify_one();
    Ok(StatusCode::NO_CONTENT)
}

/// False when the Agent was not paused (no row, or `paused_until` not in the future): nothing is recorded then.
async fn unpaused(db: &PgPool, agent: &str, actor: &str) -> sqlx::Result<bool> {
    let done = sqlx::query(&format!(
        "with p as (update agents_state set paused_until = null where agent = $1 and paused_until > now() returning agent)
         insert into agent_actions (agent, action, actor, spent_today) select agent, 'unpause', $2, {SPENT_TODAY} from p"
    ))
    .bind(agent)
    .bind(actor)
    .execute(db)
    .await?;
    Ok(done.rows_affected() == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    async fn run(db: &PgPool, cost: f64) {
        sqlx::query("insert into runs (agent, workspace_user, state, started_at, cost) values ('a', 'u', 'succeeded', now(), $1)").bind(cost).execute(db).await.unwrap();
    }

    #[tokio::test]
    async fn unpause_counts_only_later_spend_toward_the_cap() {
        let (db, _pg) = crate::testdb::migrated().await;
        run(&db, 0.04).await;
        assert!(!unpaused(&db, "a", "op").await.unwrap(), "no agents_state row: not paused");
        sqlx::query("insert into agents_state (agent, healthy, paused_until) values ('a', true, now() + interval '1 hour')").execute(&db).await.unwrap();
        assert!((cap_spent(&db, "a").await.unwrap() - 0.04).abs() < 1e-9, "before: all of today's spend");
        assert!(unpaused(&db, "a", "op").await.unwrap());
        assert!(!unpaused(&db, "a", "op").await.unwrap(), "no longer paused");
        assert!(cap_spent(&db, "a").await.unwrap().abs() < 1e-9, "the old spend no longer counts");
        assert!((spent_today(&db, "a").await.unwrap() - 0.04).abs() < 1e-9, "but it is still today's spend");
        run(&db, 0.003).await;
        assert!((cap_spent(&db, "a").await.unwrap() - 0.003).abs() < 1e-9, "new spend does");
        let acts: Vec<(String, String)> = sqlx::query_as("select actor, action from agent_actions where agent = 'a'").fetch_all(&db).await.unwrap();
        assert_eq!(acts, [("op".into(), "unpause".into())]);
        // Paused again by the new spend, then unpaused again: the baseline moves up to the spend at that moment.
        sqlx::query("update agents_state set paused_until = now() + interval '1 hour' where agent = 'a'").execute(&db).await.unwrap();
        assert!(unpaused(&db, "a", "op").await.unwrap());
        assert!(cap_spent(&db, "a").await.unwrap().abs() < 1e-9);
    }

    /// The detail's recent Runs are Task Runs (ticket command-line-ui/09a): Chat Runs newer than the Agent's Task Runs do not take their places among the ten.
    #[tokio::test]
    async fn the_detail_lists_task_runs_however_many_chat_runs_are_newer() {
        let (db, _pg) = crate::testdb::migrated().await;
        let chat: i64 = sqlx::query_scalar("insert into conversations (agent) values ('lead') returning id").fetch_one(&db).await.unwrap();
        for conversation in std::iter::repeat(None).take(3).chain(std::iter::repeat(Some(chat)).take(12)) {
            sqlx::query("insert into runs (agent, workspace_user, state, conversation) values ('lead', 'u', 'succeeded', $1)").bind(conversation).execute(&db).await.unwrap();
        }
        let cfg = Config::from_value(json!({
            "operator": "op", "org": "o", "maxConcurrentRuns": 2, "chatIdleSeconds": 30, "runRetentionDays": 30, "piCommand": ["pi"], "modelsFile": "/m", "mirror": {},
            "agents": { "lead": { "role": "planner", "description": "d", "model": "anthropic/m", "runTimeout": 60 } },
        })).unwrap();
        let s = Agents { db, cfg: Arc::new(cfg), wake: Arc::new(Notify::new()), memory_dir: std::env::temp_dir() };
        let runs = detail(State(s), Path("lead".into())).await.unwrap().0.runs;
        assert_eq!((runs.len(), json!(runs).as_array().unwrap().iter().all(|r| r["conversation"].is_null())), (3, true), "its three Task Runs, though the last twelve Runs are Chat Runs");
    }

    /// `GET /api/agents` and `/api/agents/{name}` carry the Title: the string when set, null when not.
    #[tokio::test]
    async fn both_agent_responses_carry_the_title() {
        use tower::ServiceExt;
        let (db, _pg) = crate::testdb::migrated().await;
        let agent = |extra: Value| {
            let mut a = json!({ "role": "planner", "description": "d", "model": "anthropic/m", "runTimeout": 60 });
            a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            a
        };
        let cfg = Config::from_value(json!({
            "operator": "op", "org": "o", "maxConcurrentRuns": 2, "chatIdleSeconds": 30, "runRetentionDays": 30, "piCommand": ["pi"], "modelsFile": "/m", "mirror": {},
            "agents": { "lead": agent(json!({ "title": "Lead planner" })), "plain": agent(json!({})) },
        })).unwrap();
        let app = router(db, Arc::new(cfg), Arc::new(Notify::new()), std::env::temp_dir());
        let get = |path: &'static str| {
            let app = app.clone();
            async move {
                let response = app.oneshot(axum::http::Request::get(path).body(axum::body::Body::empty()).unwrap()).await.unwrap();
                assert_eq!(response.status(), StatusCode::OK, "{path}");
                serde_json::from_slice::<Value>(&axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap()
            }
        };
        let list = get("/api/agents").await;
        let title = |name: &str| list.as_array().unwrap().iter().find(|a| a["name"] == name).unwrap().as_object().unwrap().get("title").cloned();
        assert_eq!((title("lead"), title("plain")), (Some(json!("Lead planner")), Some(Value::Null)), "the list: set, then null rather than absent");
        let (lead, plain) = (get("/api/agents/lead").await, get("/api/agents/plain").await);
        assert_eq!((lead.get("title"), plain.get("title")), (Some(&json!("Lead planner")), Some(&Value::Null)), "the detail");
    }
}
