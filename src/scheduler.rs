//! The sweep (ADR 0004): reads Gitea, asks the Runnable evaluator what may start, takes Claims and hands Runs to the supervisor.
use crate::{
    provision::{gitea, Config, Gitea},
    runnable::{self, Issue, Runnable},
    supervisor::{Supervisor, Task, Workspace},
};
use reqwest::Method;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::{collections::HashSet, sync::Arc};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Never waits: with every Workspace in use it starts nothing and takes no Claim, and a later sweep tries again.
/// ponytail: sequential, one item at a time.
/// `ui` is where the Operator reaches the UI (`FERRO_URL`): Gitea comments link to it.
pub async fn sweep(cfg: &Config, db: &PgPool, supervisor: &Arc<Supervisor>, ui: &str) -> Result<()> {
    let g = gitea(cfg)?;
    let issues = snapshot(&g, cfg).await?;
    let claims: HashSet<(String, i64)> = sqlx::query_as("select repo, issue from claims").fetch_all(db).await?.into_iter().collect();
    let unhealthy: HashSet<String> = sqlx::query_scalar("select agent from agents_state where not healthy").fetch_all(db).await?.into_iter().collect();
    for r in runnable::runnable(&issues, |a| cfg.has_agent(a), &claims, &unhealthy) {
        // Before the Claim, so a Claim always has a Run behind it.
        let Some(ws) = supervisor.try_workspace() else { break };
        if let Err(e) = start(&g, db, supervisor, ws, &r, ui).await {
            eprintln!("starting a run for {}#{} failed: {e}", r.issue.repo, r.issue.number);
        }
    }
    Ok(())
}

/// Every open issue of the org's repos. Blockers are fetched only for issues that could be Runnable.
/// ponytail: lists every repo and issue each sweep; fine for a LAN-sized Ferro.
async fn snapshot(g: &Gitea, cfg: &Config) -> Result<Vec<Issue>> {
    let mut issues = vec![];
    for repo in pages(g, &format!("/orgs/{}/repos?", cfg.org)).await? {
        let repo = repo["full_name"].as_str().ok_or("repo without full_name")?.to_string();
        for i in pages(g, &format!("/repos/{repo}/issues?state=open&type=issues&")).await? {
            let number = i["number"].as_i64().ok_or("issue without number")?;
            let assignees: Vec<String> = i["assignees"].as_array().into_iter().flatten().filter_map(|a| Some(a["login"].as_str()?.to_string())).collect();
            let open_blockers = match assignees.as_slice() {
                [agent] if cfg.has_agent(agent) => {
                    pages(g, &format!("/repos/{repo}/issues/{number}/dependencies?")).await?.iter().filter(|b| b["state"] == "open").count()
                }
                _ => 0,
            };
            issues.push(Issue {
                repo: repo.clone(),
                number,
                title: i["title"].as_str().unwrap_or_default().into(),
                url: i["html_url"].as_str().unwrap_or_default().into(),
                created: i["created_at"].as_str().unwrap_or_default().into(),
                open: i["state"] == "open",
                assignees,
                open_blockers,
            });
        }
    }
    Ok(issues)
}

/// All pages of a Gitea list as the operator; `path` ends in `?` or `&`.
async fn pages(g: &Gitea, path: &str) -> Result<Vec<Value>> {
    let mut all = vec![];
    for page in 1.. {
        let batch: Vec<Value> = g.as_operator(Method::GET, &format!("{path}limit=50&page={page}")).send().await?.error_for_status()?.json().await?;
        if batch.is_empty() {
            return Ok(all);
        }
        all.extend(batch);
    }
    unreachable!()
}

async fn start(g: &Gitea, db: &PgPool, supervisor: &Arc<Supervisor>, ws: Workspace, r: &Runnable<'_>, ui: &str) -> Result<()> {
    let Issue { repo, number, title, url, .. } = r.issue;
    // The key makes this atomic: when two sweeps race, exactly one inserts.
    let taken = sqlx::query("insert into claims (repo, issue) values ($1, $2) on conflict do nothing").bind(repo).bind(number).execute(db).await?;
    if taken.rows_affected() == 0 {
        return Ok(());
    }
    let started = begin(g, db, supervisor, ws, r).await;
    if started.is_err() {
        // No Run holds the Claim, so nothing else would release it.
        sqlx::query("delete from claims where repo = $1 and issue = $2").bind(repo).bind(number).execute(db).await?;
    }
    let (id, token) = started?;
    // The Run is already under way: a missing comment is logged, not fatal.
    // Absolute: Gitea resolves a relative link inside the repo page.
    let comment = format!("Run started: [run {id}]({ui}/runs/{id}) ({} for {title})", r.trigger);
    let posted = g.http.post(format!("{}/repos/{repo}/issues/{number}/comments", g.base)).header("Authorization", format!("token {token}"))
        .json(&json!({ "body": comment })).send().await.and_then(|r| r.error_for_status());
    if let Err(e) = posted {
        eprintln!("commenting on {url} failed: {e}");
    }
    Ok(())
}

/// Starts the Run; returns its id and the Agent's token.
async fn begin(g: &Gitea, db: &PgPool, supervisor: &Arc<Supervisor>, ws: Workspace, r: &Runnable<'_>) -> Result<(i64, String)> {
    let Issue { repo, number, title, url, .. } = r.issue;
    let token: String = sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(r.agent).fetch_one(db).await?;
    let prompt = format!("You were started by the {} trigger on {repo}#{number}: {title}\n{url}\nYour repository is cloned in the current directory.", r.trigger);
    let task = Task { repo: repo.clone(), issue: *number, token: token.clone(), gitea: g.base.trim_end_matches("/api/v1").into(), trigger: r.trigger };
    Ok((supervisor.start_in(ws, r.agent, &prompt, Some(task)).await?, token))
}
