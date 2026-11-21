//! The sweep (ADR 0004): reads Gitea, asks the Runnable evaluator what may start, takes Claims and hands Runs to the supervisor.
use crate::{
    provision::{gitea, Config, Gitea},
    runnable::{self, Issue, PastRun, Pull, Runnable, REWORK_CAP},
    supervisor::{Supervisor, Task, Workspace},
};
use reqwest::Method;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::{collections::{HashMap, HashSet}, sync::Arc};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Never waits: with every Workspace in use it starts nothing and takes no Claim, asks the idle Chat Runs to end, and a later sweep tries again.
/// Only the loop in `main` calls it, and a webhook wake-up is just another turn of that loop, so two sweeps never overlap: no race for Workspaces or Claims between sweeps
/// (the Workspace take and the Claim insert are atomic anyway, as a chat message takes Workspaces too).
/// ponytail: sequential, one item at a time.
/// `ui` is where the Operator reaches the UI (`FERRO_URL`): Gitea comments link to it.
pub async fn sweep(cfg: &Config, db: &PgPool, supervisor: &Arc<Supervisor>, ui: &str) -> Result<()> {
    let g = gitea(cfg)?;
    // Everything from the database first, Claims before the rest, and only then Gitea. A Run ends in this order: its Gitea changes (all made before Pi settled),
    // its progress mark, then its Claim goes. So a Claim missing from the snapshot belongs to a Run that ended before the Gitea read began, whose changes that
    // read shows, and its mark is already in the table the marks are read from, after the Claims. Read the other way round, a Run ending between the two reads
    // would be judged on Gitea as it was before the Run's changes, with no Claim to stop a second Run on the item. A Claim that is released after the snapshot
    // only holds its item back for one more sweep.
    let claims: HashSet<(String, i64)> = sqlx::query_as("select repo, issue from claims").fetch_all(db).await?.into_iter().collect();
    let marks: HashMap<(String, i64, String), i64> = sqlx::query_as("select repo, issue, agent, seen from progress_marks")
        .fetch_all(db).await?.into_iter().map(|(repo, issue, agent, seen)| ((repo, issue, agent), seen)).collect();
    let (runs, unavailable) = (past_runs(db).await?, unavailable(db).await?);
    let (issues, pulls) = snapshot(&g, cfg, db).await?;
    for (repo, number) in runnable::escalations(&issues, &pulls, |a| cfg.has_agent(a)) {
        if let Err(e) = escalate(&g, repo, number, "multiple assignees not allowed: an item has one assignee, so that it is clear who owns it.").await {
            eprintln!("escalating {repo}#{number} failed: {e}");
        }
    }
    for (repo, number) in runnable::rework_capped(&pulls, |a| cfg.has_agent(a), &runs, &claims) {
        if let Err(e) = escalate(&g, repo, number, &format!("Rework cap reached ({REWORK_CAP} cycles): the reviewer and the author have not converged.")).await {
            eprintln!("escalating {repo}#{number} failed: {e}");
        }
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() as i64;
    // The evaluator orders (oldest first) and applies each Agent's cap over the live counts; the global cap is the pool's, met below by starting in that order until it is full.
    for r in runnable::runnable(&issues, &pulls, |a| cfg.has_agent(a), |a| cfg.has_reviewer(a), &runs, &marks, &claims, &unavailable, now, &supervisor.live(), |a| cfg.concurrency_cap(a)) {
        // Before the Claim, so a Claim always has a Run behind it.
        // Idle Chat Runs end so that a later sweep finds a Workspace; Task Runs end by themselves.
        let Some(ws) = supervisor.try_workspace(r.agent) else {
            if supervisor.pool_full() {
                supervisor.end_idle_chats();
                break;
            }
            // Not the pool: a Chat Run of this Agent took its last slot since the live counts were read. Its later items wait for the next sweep; others go on.
            continue;
        };
        if let Err(e) = start(&g, db, supervisor, ws, &r, ui).await {
            eprintln!("starting a run for {}#{} failed: {e}", r.repo, r.number);
        }
    }
    Ok(())
}

/// Escalation: hands `repo#number` (an issue or a pull request) to the Operator alone, then says why in one comment, both as the Operator's Gitea user.
/// The reassignment goes first and is what stops a repeat: the item no longer qualifies, so a later sweep leaves it be, with no table of Escalations.
/// A comment that then fails is only logged, never retried; the other order would post it again on every sweep for as long as the reassignment failed.
/// The Operator's own change is no wake-up for an Agent: nobody else is assigned to the item, and when the Operator hands it to one Agent, that is a change by someone else.
async fn escalate(g: &Gitea, repo: &str, number: i64, why: &str) -> Result<()> {
    g.as_operator(Method::PATCH, &format!("/repos/{repo}/issues/{number}")).json(&json!({ "assignees": [g.operator] })).send().await?.error_for_status()?;
    let body = format!("Escalation: {why} Assigned to {} alone; assign it to a single Agent to hand it back.", g.operator);
    g.as_operator(Method::POST, &format!("/repos/{repo}/issues/{number}/comments")).json(&json!({ "body": body })).send().await?.error_for_status()?;
    Ok(())
}

/// Paused ones too: the pause lifts by itself once `paused_until` has passed.
async fn unavailable(db: &PgPool) -> Result<HashSet<String>> {
    Ok(sqlx::query_scalar("select agent from agents_state where not healthy or paused_until > now()").fetch_all(db).await?.into_iter().collect())
}

/// Every Task Run, for the evaluator's last Run and Rework count (`runnable::PastRun`).
/// ponytail: the whole table each sweep, which is fine at a Ferro's volume; fold it in SQL when the table outgrows that.
async fn past_runs(db: &PgPool) -> Result<Vec<PastRun>> {
    Ok(sqlx::query_as("select repo, issue, agent, coalesce(trigger, ''), state, floor(extract(epoch from started_at))::bigint from runs where repo is not null")
        .fetch_all(db).await?.into_iter().map(|(repo, number, agent, trigger, state, started)| PastRun { repo, number, agent, trigger, state, started }).collect())
}

/// A Task Run on `repo#number` has ended in a state that leaves a mark (`runnable::leaves_mark`; the caller checks): when the item is still Runnable for `agent`,
/// the no-progress rule starts here, recording the newest event the item has. The item is read as a sweep does, but without any earlier mark and the Run's own Claim,
/// which the caller releases after this so that no sweep starts the item again first. `pull`: the item is a pull request.
/// ponytail: reads the item's whole repo; a failure leaves no mark (the caller logs it), so the item may run once more.
pub async fn mark_progress(cfg: &Config, db: &PgPool, repo: &str, number: i64, agent: &str, pull: bool) -> Result<()> {
    let (issues, pulls) = repo_snapshot(&gitea(cfg)?, cfg, db, repo, !pull).await?;
    let (runs, unavailable) = (past_runs(db).await?, unavailable(db).await?);
    // Whether it is Runnable at all is the question here, not whether its requests have settled yet.
    let runnable = runnable::runnable(&issues, &pulls, |a| cfg.has_agent(a), |a| cfg.has_reviewer(a), &runs, &HashMap::new(), &HashSet::new(), &unavailable, i64::MAX, &HashMap::new(), |_| None);
    if let Some(r) = runnable.iter().find(|r| r.number == number && r.agent == agent) {
        sqlx::query("insert into progress_marks (agent, repo, issue, seen) values ($1, $2, $3, $4) on conflict (agent, repo, issue) do update set seen = $4")
            .bind(agent).bind(repo).bind(number).bind(r.seen).execute(db).await?;
    }
    Ok(())
}

/// How many pull requests that close the issue are still in progress. Gitea records `Closes #n` as a `pull_ref` comment on the issue
/// (ref_action "closes", neutered when the pull request drops it), and the comment's `ref_issue` is the pull request as it is now.
/// A merge closes the issue too, but only after it has marked the pull request merged (and closed), so for that moment, longer on a loaded host,
/// the issue is open with no open pull request: a merged one counts until the issue is closed and drops out of the listing (ticket 84).
/// A merge closes the issue whatever branch the pull request targets (the `sweep` check merges one into a non-default branch to keep it so), so the base branch does not matter here.
fn closing_pulls(timeline: &[Value]) -> usize {
    timeline.iter().filter(|c| c["type"] == "pull_ref" && c["ref_action"] == "closes" && (c["ref_issue"]["state"] == "open" || c["ref_issue"]["pull_request"]["merged"] == true)).count()
}

/// When the Operator last assigned someone to the item (`Pull::operator_assigned`): the newest timeline `assignees` event by them that adds an assignee,
/// as Gitea's timestamp. Ferro's own Escalation is one, and so is the Operator handing the item back.
fn operator_assigned<'a>(timeline: &'a [Value], operator: &str) -> Option<&'a str> {
    let by_operator = |c: &&Value| c["type"] == "assignees" && c["user"]["login"] == operator && c["removed_assignee"] != true;
    timeline.iter().filter(by_operator).max_by_key(|c| c["id"].as_i64()).and_then(|c| c["created_at"].as_str())
}

/// When the newest review request (`review_request` event: a request, or the withdrawal of one) happened, as Gitea's timestamp (`Pull::last_request`).
fn last_request(timeline: &[Value]) -> Option<&str> {
    timeline.iter().filter(|c| c["type"] == "review_request").max_by_key(|c| c["id"].as_i64()).and_then(|c| c["created_at"].as_str())
}

/// Seconds since the epoch of a Gitea timestamp.
async fn epoch(db: &PgPool, at: &str) -> Result<i64> {
    Ok(sqlx::query_scalar("select floor(extract(epoch from $1::timestamptz))::bigint").bind(at).fetch_one(db).await?)
}

/// (id, actor) of each timeline event. Ferro acts as the Operator's Gitea user, so what it does there is the Operator's change as far as this can tell;
/// it comments on items only through the Agent's own token, which never counts for that Agent.
fn events(timeline: &[Value]) -> Vec<(i64, String)> {
    timeline.iter().filter_map(|c| Some((c["id"].as_i64()?, c["user"]["login"].as_str().unwrap_or_default().to_string()))).collect()
}

/// Every open issue and pull request of the org's repos. Blockers and closing pull requests are fetched only for issues that could be Runnable.
/// A repo that fails to read (deleted mid-sweep, a 5xx, an odd state) is logged and left out whole, never half-read into the Runnable evaluator;
/// only the org listing failing fails the sweep.
/// ponytail: lists every repo and issue each sweep; fine for a LAN-sized Ferro.
async fn snapshot(g: &Gitea, cfg: &Config, db: &PgPool) -> Result<(Vec<Issue>, Vec<Pull>)> {
    let (mut issues, mut pulls) = (vec![], vec![]);
    for repo in pages(g, &format!("/orgs/{}/repos?", cfg.org)).await? {
        // Gitea answers 404 to a pull request listing of an empty repo (a chatting Agent may create one) or one with pull requests disabled,
        // which would fail every sweep: such a repo has no pull requests, and its issues are still read.
        let no_pulls = repo["empty"] == true || repo["has_pull_requests"] == false;
        let repo = repo["full_name"].as_str().ok_or("repo without full_name")?.to_string();
        match repo_snapshot(g, cfg, db, &repo, no_pulls).await {
            Ok((i, p)) => {
                issues.extend(i);
                pulls.extend(p);
            }
            Err(e) => eprintln!("reading {repo} failed, skipping it this sweep: {e}"),
        }
    }
    Ok((issues, pulls))
}

async fn repo_snapshot(g: &Gitea, cfg: &Config, db: &PgPool, repo: &str, no_pulls: bool) -> Result<(Vec<Issue>, Vec<Pull>)> {
    let (mut issues, mut pulls) = (vec![], vec![]);
    for i in pages(g, &format!("/repos/{repo}/issues?state=open&type=issues&")).await? {
        let number = i["number"].as_i64().ok_or("issue without number")?;
        let assignees: Vec<String> = i["assignees"].as_array().into_iter().flatten().filter_map(|a| Some(a["login"].as_str()?.to_string())).collect();
        let (open_blockers, closing_pulls, events) = match assignees.as_slice() {
            [agent] if cfg.has_agent(agent) => {
                let blockers = pages(g, &format!("/repos/{repo}/issues/{number}/dependencies?")).await?.iter().filter(|b| b["state"] == "open").count();
                let timeline = pages(g, &format!("/repos/{repo}/issues/{number}/timeline?")).await?;
                (blockers, closing_pulls(&timeline), events(&timeline))
            }
            _ => (0, 0, vec![]),
        };
        issues.push(Issue {
            repo: repo.into(),
            number,
            title: i["title"].as_str().unwrap_or_default().into(),
            url: i["html_url"].as_str().unwrap_or_default().into(),
            created: i["created_at"].as_str().unwrap_or_default().into(),
            open: i["state"] == "open",
            assignees,
            open_blockers,
            closing_pulls,
            events,
        });
    }
    for p in if no_pulls { vec![] } else { pages(g, &format!("/repos/{repo}/pulls?state=open&")).await? } {
        let number = p["number"].as_i64().ok_or("pull request without number")?;
        let requested: Vec<&str> = p["requested_reviewers"].as_array().into_iter().flatten().filter_map(|u| u["login"].as_str()).collect();
        // Gitea lists a reviewer as requested until their review is dismissed, so a pending one is whose latest review is still the request.
        // `requested_reviewers` is ordered by update time, to the second, with ties in no set order. The reviews come by creation time then id,
        // so the position of a reviewer's latest review (the request, while pending) is the request order.
        let mut latest: HashMap<&str, (usize, &str)> = HashMap::new();
        let assignees: Vec<String> = p["assignees"].as_array().into_iter().flatten().filter_map(|a| Some(a["login"].as_str()?.to_string())).collect();
        let (reviews, events, operator_assigned, last_request) = if requested.is_empty() && !matches!(assignees.as_slice(), [a] if cfg.has_agent(a)) { (vec![], vec![], 0, 0) } else {
            let timeline = pages(g, &format!("/repos/{repo}/issues/{number}/timeline?")).await?;
            let assigned = match operator_assigned(&timeline, &g.operator) { Some(at) => epoch(db, at).await?, None => 0 };
            let requested_at = match last_request(&timeline) { Some(at) => epoch(db, at).await?, None => 0 };
            (pages(g, &format!("/repos/{repo}/pulls/{number}/reviews?")).await?, events(&timeline), assigned, requested_at)
        };
        for (at, r) in reviews.iter().enumerate().filter(|(_, r)| r["dismissed"] != true) {
            if let (Some(user), Some(state @ ("APPROVED" | "REQUEST_CHANGES" | "REQUEST_REVIEW"))) = (r["user"]["login"].as_str(), r["state"].as_str()) {
                latest.insert(user, (at, state));
            }
        }
        let mut pending: Vec<_> = requested.into_iter().filter(|u| latest.get(u).is_none_or(|l| l.1 == "REQUEST_REVIEW")).collect();
        pending.sort_by_key(|u| latest.get(u).map_or(0, |l| l.0));
        let reviewers = pending.into_iter().map(String::from).collect();
        // Official reviews only (whitelisted reviewers, ticket 79); the latest one that approved or asked for changes decides.
        let decisive = reviews.iter().rfind(|r| r["official"] == true && r["dismissed"] != true && matches!(r["state"].as_str(), Some("APPROVED" | "REQUEST_CHANGES")));
        let changes_requested = match decisive.filter(|r| r["state"] == "REQUEST_CHANGES").and_then(|r| r["submitted_at"].as_str()) {
            Some(at) => Some(epoch(db, at).await?),
            None => None,
        };
        pulls.push(Pull {
            repo: repo.into(),
            number,
            title: p["title"].as_str().unwrap_or_default().into(),
            url: p["html_url"].as_str().unwrap_or_default().into(),
            created: p["created_at"].as_str().unwrap_or_default().into(),
            draft: p["draft"].as_bool().unwrap_or(false),
            reviewers,
            assignees,
            branch: p["head"]["ref"].as_str().unwrap_or_default().into(),
            changes_requested,
            events,
            last_request,
            operator_assigned,
        });
    }
    Ok((issues, pulls))
}

/// All pages of a Gitea list as the operator; `path` ends in `?` or `&`.
async fn pages(g: &Gitea, path: &str) -> Result<Vec<Value>> {
    let mut all = vec![];
    for page in 1.. {
        // Option: an empty timeline page is JSON `null`, not `[]`.
        let batch: Option<Vec<Value>> = g.as_operator(Method::GET, &format!("{path}limit=50&page={page}")).send().await?.error_for_status()?.json().await?;
        let batch = batch.unwrap_or_default();
        if batch.is_empty() {
            return Ok(all);
        }
        all.extend(batch);
    }
    unreachable!()
}

async fn start(g: &Gitea, db: &PgPool, supervisor: &Arc<Supervisor>, ws: Workspace, r: &Runnable<'_>, ui: &str) -> Result<()> {
    let Runnable { repo, number, title, url, .. } = *r;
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
    if let Err(e) = comment(g, &token, repo, number, format!("Run started: [run {id}]({ui}/runs/{id}) ({} for {title})", r.trigger)).await {
        eprintln!("commenting on {url} failed: {e}");
    }
    Ok(())
}

/// Posts `body` on the issue or pull request as the Agent that owns `token`.
async fn comment(g: &Gitea, token: &str, repo: &str, number: i64, body: String) -> reqwest::Result<()> {
    g.http.post(format!("{}/repos/{repo}/issues/{number}/comments", g.base)).header("Authorization", format!("token {token}"))
        .json(&json!({ "body": body })).send().await?.error_for_status().map(drop)
}

/// One comment on the item of each Task Run that startup interrupted (`Supervisor::recover`), as its Agent like the "Run started" one. Called once Gitea is
/// up and the Agents are provisioned, before the first sweep; a comment that fails is logged, never retried. The Agent's own comment is no change that
/// holds the item back (`events`), and an interrupted Run leaves no progress mark, so the item is Runnable again as soon as its Claim is gone.
pub async fn announce_interrupted(cfg: &Config, db: &PgPool, ui: &str, runs: Vec<(i64, String, String, i64)>) -> Result<()> {
    let g = gitea(cfg)?;
    for (id, agent, repo, number) in runs {
        let said = async {
            let token: String = sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(&agent).fetch_one(db).await?;
            let body = format!("Run interrupted: [run {id}]({ui}/runs/{id}) was cut short because Ferromancer stopped. This item is Runnable again.");
            comment(&g, &token, &repo, number, body).await.map_err(Into::into) as Result<()>
        };
        if let Err(e) = said.await {
            eprintln!("commenting on {repo}#{number} about interrupted run {id} failed: {e}");
        }
    }
    Ok(())
}

/// Ticket 29: every Task Run leaves a comment. When the Agent said nothing on its item during Run `id`, posts the one failure comment, as the Agent like the
/// "Run started" one, so that it is no change by someone else: it neither wakes the item nor is it the Operator's, as a comment from their account would be.
/// Called as the Run ends, before its progress mark and Claim release (`supervisor::launch`), so the mark already covers it and no sweep sees the item without it.
/// Gitea stamps whole seconds, rounded down, so "during the Run" compares with the Run's start rounded down the same way (one clock for both).
/// ponytail: an Agent comment of the second before the start, in that same second, passes for one.
/// A cancelled Run (ticket 42) always gets its one comment saying so, whatever the Agent said, and not the failure one; it links to `/runs/` like the others, so it is no word of the Agent's.
pub async fn comment_if_silent(cfg: &Config, db: &PgPool, t: &Task, agent: &str, id: i64, state: &str, reason: &str, ui: &str) -> Result<()> {
    let g = gitea(cfg)?;
    if state == "cancelled" {
        return Ok(comment(&g, &t.token, &t.repo, t.issue, format!("Run {id} was cancelled by the Operator. [run {id}]({ui}/runs/{id})")).await?);
    }
    let timeline = pages(&g, &format!("/repos/{}/issues/{}/timeline?", t.repo, t.issue)).await?;
    let spoke: bool = sqlx::query_scalar("select coalesce(bool_or(c::timestamptz >= date_trunc('second', r.started_at)), false) from unnest($1::text[]) c, runs r where r.id = $2")
        .bind(agent_words(&timeline, agent)).bind(id).fetch_one(db).await?;
    if !spoke {
        comment(&g, &t.token, &t.repo, t.issue, format!("Run {id} ended ({state}: {reason}) without a comment. [run {id}]({ui}/runs/{id})")).await?;
    }
    Ok(())
}

/// When (Gitea's timestamp) each of the Agent's own words on the item was said: its comments, reviews and inline review comments, but not Ferromancer's comments
/// under its account (the Run started, interrupted and silent-Run ones, which all link to `/runs/`).
fn agent_words<'a>(timeline: &'a [Value], agent: &str) -> Vec<&'a str> {
    timeline.iter().filter(|c| matches!(c["type"].as_str(), Some("comment" | "review" | "code")) && c["user"]["login"] == agent && !c["body"].as_str().unwrap_or_default().contains("/runs/"))
        .filter_map(|c| c["created_at"].as_str()).collect()
}

/// Starts the Run; returns its id and the Agent's token.
async fn begin(g: &Gitea, db: &PgPool, supervisor: &Arc<Supervisor>, ws: Workspace, r: &Runnable<'_>) -> Result<(i64, String)> {
    let Runnable { repo, number, title, url, .. } = *r;
    let token: String = sqlx::query_scalar("select token from agent_tokens where agent = $1").bind(r.agent).fetch_one(db).await?;
    // Only the number: a branch name is the pull request author's string, and Gitea keeps `refs/pull/N/head` for branch and AGit pull requests alike.
    let head = (r.trigger != "issue").then(|| format!("refs/pull/{number}/head"));
    let what = if head.is_some() { "pull request" } else { "issue" };
    let at = head.as_ref().map(|h| format!(" and checked out at its head ({h}, detached)")).unwrap_or_default();
    let then = match (r.trigger, r.later) {
        ("review", 0) => " Your approval completes the review: once you approve, merge the pull request.".into(),
        ("review", n) => format!(" {n} more reviewer(s) follow you: approve if it is good, but do not merge, the last reviewer merges."),
        ("rework", _) => {
            // The Workspace is a detached head, so the Agent needs the branch to push to. It is Gitea's string: it goes only into this prompt (RPC stdin), never a command line.
            // ponytail: a pull request whose branch fails this is never started, and logged every sweep.
            let branch = r.branch;
            if branch.is_empty() || branch.starts_with('-') || !branch.chars().all(|c| c.is_ascii_alphanumeric() || "._/-".contains(c)) {
                return Err(format!("the branch name {branch:?} of {repo}#{number} is not one to push to").into());
            }
            format!(" A reviewer requested changes: address them, then push your commits to the pull request's branch with `git push origin HEAD:'{branch}'` and request the reviewer's review again.")
        }
        _ => String::new(),
    };
    let prompt = format!("You were started by the {} trigger on {what} {repo}#{number}: {title}\n{url}\nYour repository is cloned in the current directory{at}.{then}", r.trigger);
    let task = Task { repo: repo.to_string(), issue: number, token: token.clone(), gitea: g.base.trim_end_matches("/api/v1").into(), trigger: r.trigger, checkout: head };
    Ok((supervisor.start_in(ws, r.agent, &prompt, Some(task)).await?, token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operator_assigned_is_the_latest_assignment_by_the_operator() {
        let assign = |id: i64, by: &str, removed: bool, at: &str| json!({ "id": id, "type": "assignees", "user": { "login": by }, "removed_assignee": removed, "created_at": at });
        let timeline = [assign(1, "dev", false, "t1"), assign(2, "op", false, "t2"), assign(3, "op", true, "t3"), json!({ "id": 4, "type": "comment", "user": { "login": "op" }, "created_at": "t4" })];
        assert_eq!(operator_assigned(&timeline, "op"), Some("t2"), "not an Agent's assignment, a removal or a comment");
        assert_eq!(operator_assigned(&timeline[..1], "op"), None);
        assert_eq!(operator_assigned(&[timeline[1].clone(), assign(5, "op", false, "t5")], "op"), Some("t5"), "the newest");
    }

    #[test]
    fn agent_words_are_the_agents_own_not_ferromancers() {
        let ev = |kind: &str, by: &str, body: &str, at: &str| json!({ "type": kind, "user": { "login": by }, "body": body, "created_at": at });
        let timeline = [
            ev("comment", "dev", "Run started: [run 1](http://x/runs/1) (issue for t)", "t1"),
            ev("comment", "dev", "Run 1 ended (failed: x) without a comment. [run 1](http://x/runs/1)", "t2"),
            ev("comment", "op", "my words", "t3"),
            ev("assignees", "dev", "", "t4"),
            ev("comment", "dev", "mine", "t5"),
            ev("review", "dev", "", "t6"),
        ];
        assert_eq!(agent_words(&timeline, "dev"), ["t5", "t6"], "not Ferromancer's comments, another user's or other events");
        assert!(agent_words(&timeline[..4], "dev").is_empty());
    }

    #[test]
    fn last_request_is_the_newest_review_request_event() {
        let ev = |id: i64, kind: &str, at: &str| json!({ "id": id, "type": kind, "created_at": at });
        let timeline = [ev(1, "review_request", "t1"), ev(3, "review_request", "t3"), ev(2, "review_request", "t2"), ev(4, "comment", "t4")];
        assert_eq!(last_request(&timeline), Some("t3"), "by id, and not a comment");
        assert_eq!(last_request(&timeline[3..]), None);
    }

    #[test]
    fn closing_pulls_counts_open_and_merged_ones() {
        let pull_ref = |action: &str, state: &str, merged: bool| json!({ "type": "pull_ref", "ref_action": action, "ref_issue": { "state": state, "pull_request": { "merged": merged } } });
        assert_eq!(closing_pulls(&[pull_ref("closes", "open", false)]), 1);
        // The merge has marked the pull request merged and closed, and has not yet closed the issue.
        assert_eq!(closing_pulls(&[pull_ref("closes", "closed", true)]), 1);
        assert_eq!(closing_pulls(&[pull_ref("closes", "closed", false)]), 0);
        assert_eq!(closing_pulls(&[pull_ref("neutered", "open", false), json!({ "type": "comment" })]), 0);
    }
}
