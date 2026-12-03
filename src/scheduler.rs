//! The sweep (ADR 0004): reads Gitea, asks the Runnable evaluator what may start, takes Claims and hands Runs to the supervisor.
use crate::{
    provision::{gitea, Config, Gitea},
    resolution::{self, Check},
    runnable::{self, Issue, PastRun, Pull, Runnable, Startable, REWORK_CAP},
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
/// Returns the repos it could not read this sweep (logged, and left out whole): the tests assert on them rather than on the log.
/// `skew` is how far ahead of the real clock the sweep reads it, in seconds: production passes 0, and a test `SETTLE`, so that a review's quiet
/// period (`REQUESTS_SETTLE`) has gone by without waiting for it (tickets 130, 131). The clock is read where it is used, just before the evaluator
/// (a pass's provisioning and protection are not charged to it), and nowhere else in the sweep.
pub async fn sweep(cfg: &Config, db: &PgPool, supervisor: &Arc<Supervisor>, ui: &str, skew: i64) -> Result<Vec<String>> {
    let g = gitea(cfg)?;
    // Everything from the database first, Claims before the rest, and only then Gitea. A Run ends in this order: its Gitea changes (all made before Pi settled),
    // its progress mark, then its Claim goes. So a Claim missing from the snapshot belongs to a Run that ended before the Gitea read began, whose changes that
    // read shows, and its mark is already in the table the marks are read from, after the Claims. Read the other way round, a Run ending between the two reads
    // would be judged on Gitea as it was before the Run's changes, with no Claim to stop a second Run on the item. A Claim that is released after the snapshot
    // only holds its item back for one more sweep.
    let claims: HashSet<(String, i64)> = sqlx::query_as("select repo, issue from claims").fetch_all(db).await?.into_iter().collect();
    let marks: runnable::Marks = sqlx::query_as("select repo, issue, agent, seen, edited from progress_marks")
        .fetch_all(db).await?.into_iter().map(|(repo, issue, agent, seen, edited)| ((repo, issue, agent), (seen, edited))).collect();
    let (runs, unavailable) = (past_runs(db).await?, unavailable(db).await?);
    let (issues, pulls, skipped) = snapshot(&g, cfg, db).await?;
    let mut escalated = HashSet::new();
    for (repo, number) in runnable::escalations(&issues, &pulls, |a| cfg.has_agent(a)) {
        escalated.insert((repo, number));
        if let Err(e) = escalate(&g, repo, number, "multiple assignees not allowed: an item has one assignee, so that it is clear who owns it.").await {
            eprintln!("escalating {repo}#{number} failed: {e}");
        }
    }
    for (repo, number) in runnable::rework_capped(&pulls, |a| cfg.has_agent(a), &runs, &claims) {
        if let Err(e) = escalate(&g, repo, number, &format!("Rework cap reached ({REWORK_CAP} cycles): the author and the reviewers or the Merger have not converged.")).await {
            eprintln!("escalating {repo}#{number} failed: {e}");
        }
    }
    // A pull request that would be in a Merge Queue but for a reviewer its ticket names who has not approved, with no request open to wait for, is Escalated naming them.
    for (p, missing) in runnable::short_of_reviewers(&pulls, &g.operator, &claims) {
        escalated.insert((p.repo.as_str(), p.number));
        if let Err(e) = escalate(&g, &p.repo, p.number, &format!("its ticket's `## Reviewers` names {} who {} not approved, so it cannot join the Merge Queue.", missing.join(", "), if missing.len() == 1 { "has" } else { "have" })).await {
            eprintln!("escalating {}#{} failed: {e}", p.repo, p.number);
        }
    }
    // Each Merge Queue's front, and nothing behind it, so a repository's next pull request never merges ahead of its front. A front a Run holds a
    // Claim on (a Resolution, whose push the queue keeps at the front, `runnable::merge_queues`), or that this sweep just Escalated, waits for a later sweep.
    // One whose Resolution is unsettled (`Pull::unsettled`) is settled instead of merged.
    // A front that conflicts is Runnable for the Merger (`conflicted`); with no Merger it is Escalated.
    let mut conflicted = HashSet::new();
    for (repo, queue) in runnable::merge_queues(&pulls, &g.operator, &claims) {
        let front = queue[0];
        if claims.contains(&(repo.to_string(), front.number)) || escalated.contains(&(repo, front.number)) {
            continue;
        }
        // A Resolution that pushed and was never acted on (the backend restarted, or its Run was cancelled or interrupted): acted on now, as when its Run ends.
        if let Some((id, merger)) = &front.unsettled {
            if let Err(e) = act(&g, db, repo, front.number, merger, *id).await {
                eprintln!("settling the resolution of {repo}#{} failed: {e}", front.number);
            }
            continue;
        }
        match merge_front(&g, front, cfg.merger().is_some()).await {
            Ok(true) => { conflicted.insert((repo.to_string(), front.number)); }
            Ok(false) => {}
            Err(e) => eprintln!("merging {repo}#{} failed: {e}", front.number),
        }
    }
    let now = crate::memory::now() as i64 + skew;
    // The evaluator orders (oldest first) and applies each Agent's cap over the live counts; the global cap is the pool's, met below by starting in that order until it is full.
    let Startable { items, capped } = runnable::runnable(&issues, &pulls, |a| cfg.has_agent(a), |a| cfg.has_reviewer(a), &runs, &marks, &claims, &unavailable, cfg.merger(), &conflicted, now, &supervisor.live(), |a| cfg.concurrency_cap(a));
    // An Agent at its own cap whose items the evaluator dropped may be held back by an idle Chat Run of its own (ticket 98): that Run ends, as for a full
    // pool, so a later sweep finds the slot. Only that Agent's Chat Runs: the pool is not full, and another Agent's chat need not give up its Workspace.
    for agent in capped {
        supervisor.end_idle_chats(Some(agent)).await;
    }
    for r in items {
        // Before the Claim, so a Claim always has a Run behind it.
        // Idle Chat Runs end so that a later sweep finds a Workspace; Task Runs end by themselves.
        let Some(ws) = supervisor.try_workspace(r.agent) else {
            if supervisor.pool_full() {
                supervisor.end_idle_chats(None).await;
                break;
            }
            // Not the pool: a Chat Run of this Agent took its last slot since the live counts were read. Its later items wait for the next sweep; others go on.
            continue;
        };
        if let Err(e) = start(&g, db, supervisor, ws, &r, ui).await {
            eprintln!("starting a run for {}#{} failed: {e}", r.repo, r.number);
        }
    }
    Ok(skipped)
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

/// Merges `p`, the front of its repository's Merge Queue (`try_merge`), and Escalates what Gitea refuses. A conflict with its base is Escalated too, unless the
/// Ferro has a Merger (`resolution`): then it returns true, and the sweep makes the front Runnable for the Merger's Resolution. An Escalated pull request is the
/// Operator's, so it leaves the queue and the next one moves up.
/// ponytail: the looks hold the sweep for up to `LOOKS` seconds, once per sweep while a conflicted front waits for its Merger (busy, paused, at its cap).
async fn merge_front(g: &Gitea, p: &Pull, resolution: bool) -> Result<bool> {
    let (repo, number) = (p.repo.as_str(), p.number);
    match try_merge(g, repo, number, &p.head).await? {
        Merge::Done | Merge::Later => Ok(false),
        Merge::Conflict if resolution => Ok(true),
        Merge::Conflict => escalate(g, repo, number, &format!("it conflicts with its base `{}`, so Ferromancer cannot merge it.", p.base)).await.map(|()| false),
        Merge::Refused(why) => escalate(g, repo, number, &why).await.map(|()| false),
    }
}

enum Merge {
    Done,
    /// Not merged, and nothing to Escalate: ask again at the next sweep.
    Later,
    Conflict,
    /// Gitea's refusal, in words for an Escalation.
    Refused(String),
}

/// Asks Gitea to merge `repo#number` as the Operator without `force_merge`, so Gitea still enforces the reviewer's approval and the open review requests. It
/// matches `head` (a push since is refused as 409 "head out of date": `Later`) and deletes the head branch as the repo's default says (ADR 0002's patch).
/// A refusal: Gitea answers 405 "Please try again later" both while it re-checks mergeability (after the base moved, which the last merge just did, or
/// the head did) and for a conflict, and `mergeable` reads false for both until the re-check is done. So it looks a few times: `mergeable` false throughout
/// is a `Conflict`, true at some look is `Later`.
async fn try_merge(g: &Gitea, repo: &str, number: i64, head: &str) -> Result<Merge> {
    let answer = g.as_operator(Method::POST, &format!("/repos/{repo}/pulls/{number}/merge")).json(&json!({ "Do": "merge", "head_commit_id": head })).send().await?;
    let status = answer.status();
    if status.is_success() {
        return Ok(Merge::Done);
    }
    let body = answer.text().await?;
    let refusal = serde_json::from_str::<Value>(&body).ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or(body);
    if status.as_u16() == 405 && refusal == "Please try again later" {
        for _ in 0..LOOKS {
            let pull: Value = g.as_operator(Method::GET, &format!("/repos/{repo}/pulls/{number}")).send().await?.error_for_status()?.json().await?;
            if pull["mergeable"] != false {
                return Ok(Merge::Later);
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        return Ok(Merge::Conflict);
    }
    // A push since the snapshot: Gitea's pull request record lags the branch, so the pull request leaves the queue (or its approval is stale) by itself.
    if status.as_u16() == 409 && refusal == "head out of date" {
        return Ok(Merge::Later);
    }
    Ok(Merge::Refused(format!("Ferromancer could not merge it. Gitea answered {status}: {refusal}")))
}

/// How many times `try_merge` looks at `mergeable`, a second apart, before it calls a refused merge a conflict.
const LOOKS: usize = 10;

/// A Resolution's Run ended in `state` (`supervisor::launch`, before its Claim goes, so that the queue still holds the pull request at its front while this acts):
/// Ferromancer acts at once, without waiting for a sweep. An interrupted or cancelled Run starts again, as any Run does (the front still conflicts, and no mark is left).
/// A failed or timed-out one is Escalated. A `succeeded` one: the Merger's commit is merged if the check accepts it (ticket 03), handed back if the Merger pushed no
/// commit (linking what it said) or if the check rejects it (quoting the check), and Escalated if the base moved since (only the Operator merging by hand can do that: the pushed merge
/// commit cannot be undone without a force-push). The first two are a Hand-back (`hand_back`) to its author instead.
/// Whatever fails on the way (Gitea, the check could not run) is Escalated too: the Claim goes after this, the Merger's push has moved the head off the approval, and
/// the pull request would otherwise leave the queue with nobody to act on it.
pub async fn resolved(cfg: &Config, db: &PgPool, t: &Task, agent: &str, id: i64, state: &str, reason: &str) -> Result<()> {
    if matches!(state, "interrupted" | "cancelled") {
        return Ok(());
    }
    let g = gitea(cfg)?;
    let (repo, number) = (t.repo.as_str(), t.issue);
    if state != "succeeded" {
        return escalate(&g, repo, number, &format!("its Resolution ended {state} ({reason}).")).await;
    }
    act(&g, db, repo, number, agent, id).await
}

/// `settle`, and an Escalation when it fails: the one path for a Resolution that ended `succeeded` (`resolved`) and for one the sweep finds unsettled (`unsettled`).
async fn act(g: &Gitea, db: &PgPool, repo: &str, number: i64, merger: &str, id: i64) -> Result<()> {
    if let Err(e) = settle(g, db, repo, number, merger, id).await {
        eprintln!("acting on the end of resolution run {id} failed: {e}");
        escalate(g, repo, number, &format!("Ferromancer could not act on its Resolution: {e}.")).await?;
    }
    Ok(())
}

/// What `resolved` does with the commit a succeeded Resolution left on the pull request's branch.
async fn settle(g: &Gitea, db: &PgPool, repo: &str, number: i64, merger: &str, id: i64) -> Result<()> {
    let get = |path: String| async move { Ok::<Value, Box<dyn std::error::Error + Send + Sync>>(g.as_operator(Method::GET, &path).send().await?.error_for_status()?.json().await?) };
    let pull = get(format!("/repos/{repo}/pulls/{number}")).await?;
    if pull["state"] != "open" {
        return Ok(()); // merged or closed meanwhile
    }
    let (branch, base) = (pull["head"]["ref"].as_str().unwrap_or_default(), pull["base"]["ref"].as_str().unwrap_or_default());
    // The approval stands through a push (the rule has no `dismiss_stale_approvals`), and names the head the Resolution started from.
    let Some((_, approved)) = verdicts(&pages(g, &format!("/repos/{repo}/pulls/{number}/reviews?")).await?).0 else {
        return escalate(g, repo, number, "its approval was dismissed while its Resolution ran, so it cannot merge.").await;
    };
    // The branch, not the pull request's `head`: Gitea records a push on the pull request through a queued task, after the Run has ended.
    let commit = |v: Value| v["commit"]["id"].as_str().unwrap_or_default().to_string();
    let new = commit(get(format!("/repos/{repo}/branches/{branch}")).await?);
    if new == approved {
        let said = match merger_comment(g, db, repo, number, merger, id).await? { Some(url) => format!("Its last comment says what: {url}"), None => "It said nothing.".into() };
        return hand_back(g, repo, number, &format!("the Merger pushed no commit: it could not resolve the conflict with `{base}` without a decision the author must make. {said}")).await;
    }
    let base_head = commit(get(format!("/repos/{repo}/branches/{base}")).await?);
    let parents: Vec<String> = get(format!("/repos/{repo}/git/commits/{new}")).await?["parents"].as_array().into_iter().flatten().filter_map(|p| p["sha"].as_str().map(String::from)).collect();
    if parents.len() == 2 && parents[1] != base_head {
        return escalate(g, repo, number, &format!("its base `{base}` moved after its Resolution began, so the Merger's commit no longer merges it, and it cannot be undone without a force-push.")).await;
    }
    match resolution::check(g, repo, &approved, &base_head, &new).await? {
        Check::Rejected(why) => hand_back(g, repo, number, &format!("the Merger's commit is not one Ferromancer merges without review, so it stays on the branch for the author to build on or revert:\n\n{why}\n\n")).await,
        Check::Accepted => {
            for _ in 0..LOOKS {
                match try_merge(g, repo, number, &new).await? {
                    Merge::Done => return Ok(()),
                    Merge::Later => tokio::time::sleep(std::time::Duration::from_secs(1)).await,
                    Merge::Conflict => return escalate(g, repo, number, &format!("it still conflicts with its base `{base}` after its Resolution.")).await,
                    Merge::Refused(why) => return escalate(g, repo, number, &why).await,
                }
            }
            escalate(g, repo, number, "Gitea would not merge it after its Resolution in time.").await
        }
    }
}

/// A Hand-back: the Merger returns `repo#number`, the front of a Merge Queue, to its author. Every standing approval is dismissed as the Operator, with `why` as the
/// message (it begins `Hand-back:`, which is how the sweep reads it back, `handed_back`): the pull request has no approval, so it leaves the queue and the next moves up,
/// and its author's Rework is due (`runnable::owed`). Nothing is kept beyond Gitea's dismissal, so a restart loses nothing.
async fn hand_back(g: &Gitea, repo: &str, number: i64, why: &str) -> Result<()> {
    for review in pages(g, &format!("/repos/{repo}/pulls/{number}/reviews?")).await?.iter().filter(|r| r["dismissed"] != true && r["state"] == "APPROVED") {
        let path = format!("/repos/{repo}/pulls/{number}/reviews/{}/dismissals", review["id"]);
        g.as_operator(Method::POST, &path).json(&json!({ "message": format!("{HAND_BACK} {why}") })).send().await?.error_for_status()?;
    }
    Ok(())
}

/// What a Hand-back's dismissal message begins with.
const HAND_BACK: &str = "Hand-back:";

/// The link to the Merger's last comment on the pull request since Run `id` began (its reason, when it could not resolve), if it made one.
/// Ferromancer's own comments under its account link to `/runs/` and are not its words (`agent_words`).
async fn merger_comment(g: &Gitea, db: &PgPool, repo: &str, number: i64, merger: &str, id: i64) -> Result<Option<String>> {
    let started: i64 = sqlx::query_scalar("select floor(extract(epoch from started_at))::bigint from runs where id = $1").bind(id).fetch_one(db).await?;
    let timeline = pages(g, &format!("/repos/{repo}/issues/{number}/timeline?")).await?;
    for c in timeline.iter().rev().filter(|c| c["type"] == "comment" && c["user"]["login"] == merger && !c["body"].as_str().unwrap_or_default().contains("/runs/")) {
        if epoch(db, c["created_at"].as_str().unwrap_or_default()).await? >= started {
            return Ok(c["html_url"].as_str().map(String::from));
        }
    }
    Ok(None)
}

/// Paused ones too: the pause lifts by itself once `paused_until` has passed.
async fn unavailable(db: &PgPool) -> Result<HashSet<String>> {
    Ok(sqlx::query_scalar("select agent from agents_state where not healthy or paused_until > now()").fetch_all(db).await?.into_iter().collect())
}

const LAST_RUNS: &str = "select distinct on (agent, repo, issue) repo, issue, agent, floor(extract(epoch from started_at))::bigint from runs
    where repo is not null and state <> 'interrupted' and state <> 'cancelled' and trigger is distinct from 'resolve' order by agent, repo, issue, started_at desc";

/// The latest Task Run of each Agent on each item that was neither interrupted nor cancelled, for the evaluator's last Run (`runnable::PastRun`):
/// either was cut short, so a Rework it was started for is still owed. Not a Resolution: it is the Merger's work, not its author's, and it ends in the very Hand-back
/// a Rework is due after, so for an author who is also the Merger it would hide that Rework when the two fall in one second. A cancelled Rework still counts toward the cap (`REWORKS`).
/// The database folds it over the `runs_last` index, so only one row per Agent and item is read, not the Run table.
/// ponytail: one row per Agent and item ever run, each sweep; pass in the open items instead (a lateral lookup per item) when that outgrows a Ferro's volume.
async fn past_runs(db: &PgPool) -> Result<Vec<PastRun>> {
    Ok(sqlx::query_as(LAST_RUNS).fetch_all(db).await?.into_iter().map(|(repo, number, agent, started)| PastRun { repo, number, agent, started }).collect())
}

const REWORKS: &str = "select count(*) from runs where repo = $1 and issue = $2 and trigger = 'rework' and state <> 'interrupted'
    and started_at >= to_timestamp(($3 + 1)::double precision)";

/// Rework cycles a pull request has used (`Pull::reworks`): its Rework Runs that are not interrupted and started after `assigned`, seconds since the epoch
/// (a Run in the very second of the assignment is not counted, as Gitea's times are whole seconds). Over the `runs_reworks` index.
async fn reworks(db: &PgPool, repo: &str, number: i64, assigned: i64) -> Result<usize> {
    Ok(sqlx::query_scalar::<_, i64>(REWORKS).bind(repo).bind(number).bind(assigned).fetch_one(db).await? as usize)
}

/// A Task Run on `repo#number` has ended in a state that leaves a mark (`runnable::leaves_mark`; the caller checks): when the item is still Runnable for `agent`,
/// the no-progress rule starts here, recording the newest event the item has. The item is read as a sweep does, but without any earlier mark and the Run's own Claim,
/// which the caller releases after this so that no sweep starts the item again first. `pull`: the item is a pull request.
/// ponytail: reads the item's whole repo; a failure leaves no mark (the caller logs it), so the item may run once more.
pub async fn mark_progress(cfg: &Config, db: &PgPool, repo: &str, number: i64, agent: &str, pull: bool) -> Result<()> {
    let (issues, pulls) = repo_snapshot(&gitea(cfg)?, cfg, db, repo, !pull).await?;
    let (runs, unavailable) = (past_runs(db).await?, unavailable(db).await?);
    // Whether it is Runnable at all is the question here, not whether its requests have settled yet.
    let startable = runnable::runnable(&issues, &pulls, |a| cfg.has_agent(a), |a| cfg.has_reviewer(a), &runs, &HashMap::new(), &HashSet::new(), &unavailable, None, &HashSet::new(), i64::MAX, &HashMap::new(), |_| None);
    if let Some(r) = startable.items.iter().find(|r| r.number == number && r.agent == agent) {
        sqlx::query("insert into progress_marks (agent, repo, issue, seen, edited) values ($1, $2, $3, $4, $5) on conflict (agent, repo, issue) do update set seen = $4, edited = $5")
            .bind(agent).bind(repo).bind(number).bind(r.seen).bind(&r.edited).execute(db).await?;
    }
    Ok(())
}

/// How many pull requests that close the issue are still in progress. Gitea records `Closes #n` as a `pull_ref` comment on the issue
/// (ref_action "closes", neutered when the pull request drops it), and the comment's `ref_issue` is the pull request as it is now.
/// A merge closes the issue too, but only after it has marked the pull request merged (and closed), so for that moment, longer on a loaded host,
/// the issue is open with no open pull request: a merged one counts until the issue is closed and drops out of the listing (ticket 84).
/// A merge closes the issue whatever branch the pull request targets (a test merges one into a non-default branch to keep it so), so the base branch does not matter here.
fn closing_pulls(timeline: &[Value]) -> usize {
    timeline.iter().filter(|c| c["type"] == "pull_ref" && c["ref_action"] == "closes" && (c["ref_issue"]["state"] == "open" || c["ref_issue"]["pull_request"]["merged"] == true)).count()
}

/// Whether the timeline's newest `close` or `reopen` event is a close: the item is closed, whatever the listing it came from said. A close that lands between a sweep's
/// listing and its timeline read leaves the item open in the one and closed in the other, and the closer's event would read as a change and start a Run on a closed item.
fn closed(timeline: &[Value]) -> bool {
    let status = |c: &&Value| matches!(c["type"].as_str(), Some("close" | "reopen"));
    timeline.iter().filter(status).max_by_key(|c| c["id"].as_i64()).is_some_and(|c| c["type"] == "close")
}

/// When the Operator last assigned someone to the item (`Pull::operator_assigned`): the newest timeline `assignees` event by them that adds an assignee,
/// as Gitea's timestamp. Ferro's own Escalation is one, and so is the Operator handing the item back.
fn operator_assigned<'a>(timeline: &'a [Value], operator: &str) -> Option<&'a str> {
    let by_operator = |c: &&Value| c["type"] == "assignees" && c["user"]["login"] == operator && c["removed_assignee"] != true;
    timeline.iter().filter(by_operator).max_by_key(|c| c["id"].as_i64()).and_then(|c| c["created_at"].as_str())
}

/// When the Merger last handed the pull request back (`Pull::handed_back`): the newest timeline `dismiss_review` event by the Operator whose message is a Hand-back's
/// (`hand_back`), as Gitea's timestamp. The Operator dismissing a review by hand is not one.
fn handed_back<'a>(timeline: &'a [Value], operator: &str) -> Option<&'a str> {
    let by_hand_back = |c: &&Value| c["type"] == "dismiss_review" && c["user"]["login"] == operator && c["body"].as_str().is_some_and(|b| b.starts_with(HAND_BACK));
    timeline.iter().filter(by_hand_back).max_by_key(|c| c["id"].as_i64()).and_then(|c| c["created_at"].as_str())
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

/// Edits that add no timeline event (`Issue::edits`) of `item` (its listing entry) with its `timeline`: the item's own `updated_at` with no editor, which a body edit
/// moves (as do events, which the mark's `seen` covers anyway), and each comment edited since it was posted, with its poster. Costs no request: the timeline is read already.
/// A comment edit moves the comment's `updated_at` alone, not the item's. Only the poster, or an admin, edits a comment, so an admin's edit of an Agent's comment reads as the Agent's.
fn edits(item: &Value, timeline: &[Value]) -> Vec<(String, String)> {
    let stamp = |c: &Value| c["updated_at"].as_str().unwrap_or_default().to_string();
    let edited = timeline.iter().filter(|c| c["type"] == "comment" && c["updated_at"] != c["created_at"]);
    std::iter::once((stamp(item), String::new())).chain(edited.map(|c| (stamp(c), c["user"]["login"].as_str().unwrap_or_default().to_string()))).collect()
}

/// Each reviewer's latest undismissed review of those that approve or request changes, by login (`reviews` oldest first, as Gitea lists them).
fn latest_verdicts(reviews: &[Value]) -> HashMap<&str, &str> {
    let mut latest = HashMap::new();
    for r in reviews.iter().filter(|r| r["dismissed"] != true && matches!(r["state"].as_str(), Some("APPROVED" | "REQUEST_CHANGES"))) {
        latest.insert(r["user"]["login"].as_str().unwrap_or_default(), r["state"].as_str().unwrap_or_default());
    }
    latest
}

/// What a pull request's reviews (oldest first, as Gitea lists them) say for its Merge Queue: the completing approval, the latest undismissed official one
/// (the reviewer team's, ticket 79), as (when, the commit it was given on); and whether any reviewer's latest undismissed approval or request for
/// changes is a request for changes.
fn verdicts(reviews: &[Value]) -> (Option<(String, String)>, bool) {
    let approved = reviews.iter().filter(|r| r["dismissed"] != true).rfind(|r| r["official"] == true && r["state"] == "APPROVED")
        .map(|r| (r["submitted_at"].as_str().unwrap_or_default().to_string(), r["commit_id"].as_str().unwrap_or_default().to_string()));
    (approved, latest_verdicts(reviews).values().any(|s| *s == "REQUEST_CHANGES"))
}

/// The reviewers with a standing approval (merge-queue 06): their latest undismissed review, of those that approve or request changes, approves. A later request for
/// changes, or the dismissal of the approval, takes the reviewer out; a comment or a request for review does not.
fn approvers(reviews: &[Value]) -> Vec<String> {
    latest_verdicts(reviews).into_iter().filter(|(_, s)| *s == "APPROVED").map(|(login, _)| login.to_string()).collect()
}

/// The number of the ticket a pull request closes: the `implement` skill's `sed -n 's/^Closes #\([0-9][0-9]*\).*/\1/p' | head -n1` on its description, the first line
/// that begins `Closes #` and a number. A test runs that `sed` on the same descriptions (`the_rust_parse_is_the_skills_sed`), which keeps the two in step.
fn closes(body: &str) -> Option<&str> {
    body.lines().find_map(|l| Some(l.strip_prefix("Closes #")?.split(|c: char| !c.is_ascii_digit()).next()?).filter(|n| !n.is_empty()))
}

/// The logins in a ticket's `## Reviewers` section, in order, as the `implement` skill parses it: the lines after a `## Reviewers` heading up to the next `## ` heading,
/// each `<number>. <login>` taken for its login (the first word after the number), whatever follows it; anything else in the section is skipped. A section that names no one
/// gives none. `lines` also drops the `\r` of a CRLF line ending, which `sed` would keep in the login: the skill would then request a reviewer that does not exist.
fn reviewers_named(body: &str) -> Vec<String> {
    let mut inside = false;
    let mut named = vec![];
    for line in body.lines() {
        if inside {
            if line.starts_with("## ") {
                inside = false;
            } else if let Some(rest) = line.trim_start_matches(|c: char| c.is_ascii_digit()).strip_prefix('.').filter(|_| line.starts_with(|c: char| c.is_ascii_digit())) {
                named.extend(Some(rest.trim_start_matches(' ').split(' ').next().unwrap_or_default()).filter(|l| !l.is_empty()).map(String::from));
            }
        } else if line.starts_with("## Reviewers") {
            inside = true;
        }
    }
    named
}

/// The Resolution Run whose push `repo#number`'s branch is at, if it was never acted on (`Pull::unsettled`), as (its id, the Merger). The pull request is at the front of its Merge
/// Queue (the caller checked `runnable::eligible` apart from the head) and no Claim holds it, and its approval is of `approved`. If the branch has moved on from that, what pushed it is one of:
/// the Merger's Resolution that ended before `resolved` acted on it (ADR 0004: the backend restarted, `Supervisor::recover`; or it was cancelled or interrupted, which `resolved`
/// leaves to start again), or the author's own push, which must not merge without review. Told apart by the `runs` table and the commit alone: the latest Run on the item is a
/// `resolve` Run that is over and not failed or timed out (those were Escalated), and the head is a merge commit on `approved` that the Merger itself committed while that Run ran
/// (`made_by_resolution`). `succeeded` is included for a restart between the Run's end and `resolved`; a settled one is not approved at its head any more (merged, handed back, Escalated).
/// Costs one row of the Run table (`runs_resolutions`) per candidate, and Gitea's branch and commit only for one whose latest Run is such a Resolution.
async fn unsettled(g: &Gitea, db: &PgPool, repo: &str, number: i64, branch: &str, approved: &str) -> Result<Option<(i64, String)>> {
    let run: Option<(i64, String, String, i64, i64)> = sqlx::query_as(
        "select id, agent, state, floor(extract(epoch from started_at))::bigint, floor(extract(epoch from coalesce(ended_at, started_at)))::bigint from runs r
         where repo = $1 and issue = $2 and trigger = 'resolve' and not exists (select 1 from runs n where n.repo = r.repo and n.issue = r.issue and n.id > r.id)
         order by id desc limit 1").bind(repo).bind(number).fetch_optional(db).await?;
    let Some((id, merger, state, started, ended)) = run else { return Ok(None) };
    if !matches!(state.as_str(), "succeeded" | "interrupted" | "cancelled") {
        return Ok(None);
    }
    let head = g.as_operator(Method::GET, &format!("/repos/{repo}/branches/{branch}")).send().await?.error_for_status()?.json::<Value>().await?["commit"]["id"].as_str().unwrap_or_default().to_string();
    if head == approved {
        return Ok(None); // pushed nothing: the front starts a Resolution again if it still conflicts
    }
    let commit: Value = g.as_operator(Method::GET, &format!("/repos/{repo}/git/commits/{head}")).send().await?.error_for_status()?.json().await?;
    let parents: Vec<&str> = commit["parents"].as_array().into_iter().flatten().filter_map(|p| p["sha"].as_str()).collect();
    let (committer, at) = (commit["commit"]["committer"]["name"].as_str().unwrap_or_default(), epoch(db, commit["commit"]["committer"]["date"].as_str().unwrap_or_default()).await?);
    Ok(made_by_resolution(&parents, approved, committer, at, &merger, (started, ended)).then_some((id, merger)))
}

/// Whether a head with these `parents`, committed by `committer` at `at`, is the Merger's Resolution commit on `approved`: a merge commit (two parents) whose first is the approved
/// head, committed by the Merger (every Run's git identity is its Agent's login, `supervisor::SEED`) in the seconds its Run lasted (`started` to `ended`, whole seconds, both ends
/// included). The author's own merge of the base has the same shape; when the author is the Merger too, only the time tells them apart: theirs is made after the Run ended.
/// ponytail: a commit's time is the pusher's clock and its own claim; it is no safeguard (`resolution::check` is), only what keeps the author's push from being settled for them.
fn made_by_resolution(parents: &[&str], approved: &str, committer: &str, at: i64, merger: &str, (started, ended): (i64, i64)) -> bool {
    parents.len() == 2 && parents[0] == approved && committer == merger && (started..=ended).contains(&at)
}

/// The reviewers the ticket of a pull request (`Closes #n` in its description, `body`, in the same repository) names, in order; none when it has no ticket, the ticket cannot
/// be found (deleted, or not in this repository) or it has no reviewers. Costs one request, so the snapshot asks only for a pull request that would otherwise join a Merge Queue.
async fn ticket_reviewers(g: &Gitea, repo: &str, body: &Value) -> Result<Vec<String>> {
    let Some(n) = body.as_str().and_then(closes) else { return Ok(vec![]) };
    let answer = g.as_operator(Method::GET, &format!("/repos/{repo}/issues/{n}")).send().await?;
    if answer.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(vec![]);
    }
    Ok(reviewers_named(answer.error_for_status()?.json::<Value>().await?["body"].as_str().unwrap_or_default()))
}

/// Every open issue and pull request of the org's repos. Blockers and closing pull requests are fetched only for issues that could be Runnable.
/// A repo that fails to read (deleted mid-sweep, a 5xx, an odd state) is logged and left out whole, never half-read into the Runnable evaluator;
/// only the org listing failing fails the sweep. The repos it left out are returned, with the sweep.
/// ponytail: lists every repo and issue each sweep; fine for a LAN-sized Ferro.
async fn snapshot(g: &Gitea, cfg: &Config, db: &PgPool) -> Result<(Vec<Issue>, Vec<Pull>, Vec<String>)> {
    let (mut issues, mut pulls, mut skipped) = (vec![], vec![], vec![]);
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
            Err(e) => {
                eprintln!("reading {repo} failed, skipping it this sweep: {e}");
                skipped.push(repo);
            }
        }
    }
    Ok((issues, pulls, skipped))
}

async fn repo_snapshot(g: &Gitea, cfg: &Config, db: &PgPool, repo: &str, no_pulls: bool) -> Result<(Vec<Issue>, Vec<Pull>)> {
    let (mut issues, mut pulls) = (vec![], vec![]);
    for i in pages(g, &format!("/repos/{repo}/issues?state=open&type=issues&")).await? {
        let number = i["number"].as_i64().ok_or("issue without number")?;
        let assignees: Vec<String> = i["assignees"].as_array().into_iter().flatten().filter_map(|a| Some(a["login"].as_str()?.to_string())).collect();
        let mut open = i["state"] == "open";
        let (open_blockers, closing_pulls, events, edits) = match assignees.as_slice() {
            [agent] if cfg.has_agent(agent) => {
                let blockers = pages(g, &format!("/repos/{repo}/issues/{number}/dependencies?")).await?.iter().filter(|b| b["state"] == "open").count();
                let timeline = pages(g, &format!("/repos/{repo}/issues/{number}/timeline?")).await?;
                open &= !closed(&timeline);
                (blockers, closing_pulls(&timeline), events(&timeline), edits(&i, &timeline))
            }
            _ => (0, 0, vec![], vec![]),
        };
        issues.push(Issue {
            repo: repo.into(),
            number,
            title: i["title"].as_str().unwrap_or_default().into(),
            url: i["html_url"].as_str().unwrap_or_default().into(),
            created: i["created_at"].as_str().unwrap_or_default().into(),
            open,
            assignees,
            open_blockers,
            closing_pulls,
            events,
            edits,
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
        let draft = p["draft"].as_bool().unwrap_or(false);
        // The reviews of every pull request that may be in its Merge Queue or have a review or Rework trigger; the timeline only for the triggers.
        let reviews = if draft { vec![] } else { pages(g, &format!("/repos/{repo}/pulls/{number}/reviews?")).await? };
        let (approved, rejected) = verdicts(&reviews);
        let (events, edits, reworks, last_request, handed_back) = if requested.is_empty() && !matches!(assignees.as_slice(), [a] if cfg.has_agent(a)) { (vec![], vec![], 0, 0, None) } else {
            let timeline = pages(g, &format!("/repos/{repo}/issues/{number}/timeline?")).await?;
            let assigned = match operator_assigned(&timeline, &g.operator) { Some(at) => epoch(db, at).await?, None => 0 };
            let requested_at = match last_request(&timeline) { Some(at) => epoch(db, at).await?, None => 0 };
            // A Hand-back stands until the pull request is approved again: then it is in the Merge Queue, not owed a Rework.
            let handed_back = match handed_back(&timeline, &g.operator).filter(|_| approved.is_none()) { Some(at) => Some(epoch(db, at).await?), None => None };
            (events(&timeline), edits(&p, &timeline), reworks(db, repo, number, assigned).await?, requested_at, handed_back)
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
        let mut pull = Pull {
            repo: repo.into(),
            number,
            title: p["title"].as_str().unwrap_or_default().into(),
            url: p["html_url"].as_str().unwrap_or_default().into(),
            created: p["created_at"].as_str().unwrap_or_default().into(),
            draft,
            reviewers,
            assignees,
            branch: p["head"]["ref"].as_str().unwrap_or_default().into(),
            head: p["head"]["sha"].as_str().unwrap_or_default().into(),
            base: p["base"]["ref"].as_str().unwrap_or_default().into(),
            approved,
            rejected,
            approvers: approvers(&reviews),
            ticket_reviewers: vec![],
            unsettled: None,
            handed_back,
            changes_requested,
            events,
            edits,
            last_request,
            reworks,
        };
        // A Resolution the Merger pushed and nothing acted on (merge-queue 07): only for an approved pull request that is otherwise queued, and the branch is read only when its
        // latest Run is such a Resolution. Not `Pull::head`, which Gitea's pull request listing keeps showing as the approved commit for a while after a push.
        if let Some((_, commit)) = pull.approved.as_ref().filter(|_| runnable::eligible(&pull, &g.operator, true)) {
            pull.unsettled = unsettled(g, db, repo, number, &pull.branch, commit).await?;
        }
        // The ticket's reviewers (merge-queue 06) only for a pull request that would otherwise join a Merge Queue: at most one request per such pull request per sweep.
        if runnable::eligible(&pull, &g.operator, false) {
            pull.ticket_reviewers = ticket_reviewers(g, repo, &p["body"]).await?;
        }
        pulls.push(pull);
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
    let then = match r.trigger {
        "rework" | "resolve" => {
            // The Workspace is a detached head, so the Agent needs the branch to push to. It is Gitea's string: it goes only into this prompt (RPC stdin), never a command line.
            // ponytail: a pull request whose branch fails this is never started, and logged every sweep.
            let branch = r.branch;
            if branch.is_empty() || branch.starts_with('-') || !branch.chars().all(|c| c.is_ascii_alphanumeric() || "._/-".contains(c)) {
                return Err(format!("the branch name {branch:?} of {repo}#{number} is not one to push to").into());
            }
            if r.trigger == "rework" && r.handed_back {
                format!(" The Merger handed this pull request back from its Merge Queue, because it could not resolve the conflict with its base without a decision of yours, and dismissed its approvals: make the change, then push your commits to the pull request's branch with `git push origin HEAD:'{branch}'` and ask for review again.")
            } else if r.trigger == "rework" {
                format!(" A reviewer requested changes: address them, then push your commits to the pull request's branch with `git push origin HEAD:'{branch}'` and request the reviewer's review again.")
            } else {
                // The base is Gitea's string too, but the skill takes it from `gt`, so it is named here for the reader only.
                format!(" You are the Merger and this pull request is at the front of its Merge Queue, approved at {}, but it conflicts with its base `{}`: resolve it with the `resolve` skill. Push your one merge commit to the pull request's branch with `git push origin HEAD:'{branch}'`.", r.head, r.base)
            }
        }
        _ => String::new(),
    };
    // The Run timeout, less ten minutes to push: a timed-out Run's Workspace is wiped with whatever it had not pushed. Postgres's clock and format, so no time crate.
    let secs = supervisor.cfg.run_timeout(r.agent).as_secs().saturating_sub(600) as f64;
    let by: String = sqlx::query_scalar("select to_char(now() at time zone 'utc' + make_interval(secs => $1), 'YYYY-MM-DD HH24:MI')").bind(secs).fetch_one(db).await?;
    let prompt = format!("You were started by the {} trigger on {what} {repo}#{number}: {title}\n{url}\nYour repository is cloned in the current directory{at}.{then}\nFinish by {by} (UTC, `date -u`): ten minutes later this Run is stopped and its Workspace wiped, with anything you have not pushed.", r.trigger);
    let task = Task { repo: repo.to_string(), issue: number, token: token.clone(), gitea: g.base.trim_end_matches("/api/v1").into(), trigger: r.trigger, checkout: head };
    Ok((supervisor.start_in(ws, r.agent, &prompt, Some(task)).await?, token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdb;

    /// A Run of `agent` on `repo#issue` that started `at` seconds after the epoch.
    async fn insert(db: &PgPool, agent: &str, repo: &str, issue: i64, trigger: &str, state: &str, at: f64) {
        sqlx::query("insert into runs (agent, workspace_user, repo, issue, trigger, state, started_at) values ($1, 'pool1', $2, $3, $4, $5, to_timestamp($6))")
            .bind(agent).bind(repo).bind(issue).bind(trigger).bind(state).bind(at).execute(db).await.unwrap();
    }

    /// What the sweep read before ticket 75, kept as the reference: every Task Run, folded in Rust (ticket 26's `last_runs` and `reworks`).
    type Old = (String, i64, String, String, String, i64);
    async fn every_run(db: &PgPool) -> Vec<Old> {
        sqlx::query_as("select repo, issue, agent, coalesce(trigger, ''), state, floor(extract(epoch from started_at))::bigint from runs where repo is not null").fetch_all(db).await.unwrap()
    }
    fn old_last_runs(runs: &[Old]) -> HashMap<(String, i64, String), i64> {
        let mut last = HashMap::new();
        for (repo, number, agent, _, _, started) in runs.iter().filter(|r| r.4 != "interrupted" && r.4 != "cancelled") {
            last.entry((repo.clone(), *number, agent.clone())).and_modify(|t: &mut i64| *t = (*started).max(*t)).or_insert(*started);
        }
        last
    }
    fn old_reworks(runs: &[Old], repo: &str, number: i64, assigned: i64) -> usize {
        runs.iter().filter(|r| r.0 == repo && r.1 == number && r.3 == "rework" && r.4 != "interrupted" && r.5 > assigned).count()
    }

    /// The same Runs in, the same last Runs and Rework counts out as the whole-table read, on 100k Runs of a varied past (interrupted ones, chats, ties, every trigger),
    /// and both reads are served by their indexes.
    #[tokio::test]
    async fn the_sweeps_sql_reads_what_the_whole_table_read_gave() {
        let (db, _pg) = testdb::migrated().await;
        testdb::seed(&db, 100_000).await;
        let old = every_run(&db).await;
        let new: HashMap<_, _> = past_runs(&db).await.unwrap().into_iter().map(|r| ((r.repo, r.number, r.agent), r.started)).collect();
        assert_eq!(new, old_last_runs(&old));
        assert!(new.len() > 10_000, "{}", new.len());
        // Strictly after each assignment second, with the second of a Run's own start among them, and a pull request nothing ran on.
        let mut items: Vec<_> = old.iter().filter(|r| r.3 == "rework").map(|r| (r.0.clone(), r.1)).collect();
        items.sort();
        items.dedup();
        assert!(items.len() > 5000);
        items.push(("o/none".into(), 1));
        let t = 1_767_225_600;
        let mut most = 0;
        for (i, (repo, number)) in items.iter().enumerate().filter(|(i, _)| i % 50 == 0) {
            let own = old.iter().find(|r| &r.0 == repo && r.1 == *number && r.3 == "rework").map_or(0, |r| r.5);
            for assigned in [0, own - 1, own, t + 50_000 + i as i64, t + 200_000] {
                let counted = reworks(&db, repo, *number, assigned).await.unwrap();
                assert_eq!(counted, old_reworks(&old, repo, *number, assigned), "{repo}#{number} after {assigned}");
                most = most.max(counted);
            }
        }
        assert!(most >= 2, "{most}");
        // The plans: the fold reads the partial index alone, and a count reads the item's own Rework Runs.
        let plan: Vec<String> = sqlx::query_scalar(&format!("explain {LAST_RUNS}")).fetch_all(&db).await.unwrap();
        eprintln!("{}", plan.join("\n"));
        assert!(plan.iter().any(|l| l.contains("runs_last")) && !plan.iter().any(|l| l.contains("Seq Scan")), "{plan:?}");
        let mut conn = db.acquire().await.unwrap();
        sqlx::query(&format!("prepare p(text, bigint, bigint) as {REWORKS}")).execute(&mut *conn).await.unwrap();
        let plan: Vec<String> = sqlx::query_scalar("explain execute p('o/r1', 1, 0)").fetch_all(&mut *conn).await.unwrap();
        eprintln!("{}", plan.join("\n"));
        assert!(plan.iter().any(|l| l.contains("runs_reworks")) && !plan.iter().any(|l| l.contains("Seq Scan")), "{plan:?}");
    }

    /// Ticket 26, 35 and 42's rules, on a few Runs: an interrupted Run is neither an Agent's last Run on an item nor a Rework cycle, a cancelled one is a cycle but no last Run, and only Rework Runs on the pull request after
    /// the Operator's assignment count.
    #[tokio::test]
    async fn interrupted_and_cancelled_runs_are_not_last_runs() {
        let (db, _pg) = testdb::migrated().await;
        for (agent, repo, issue, trigger, state, at) in [
            ("dev", "o/r", 1, "issue", "succeeded", 10.5), ("dev", "o/r", 1, "rework", "failed", 30.0), ("dev", "o/r", 1, "rework", "cancelled", 20.0), ("dev", "o/r", 1, "rework", "interrupted", 40.0),
            ("rev", "o/r", 1, "review", "succeeded", 50.0), ("dev", "o/r", 2, "rework", "interrupted", 30.0), ("dev", "o/r", 3, "rework", "succeeded", 60.0), ("dev", "x/r", 1, "rework", "succeeded", 70.0),
            ("dev", "o/r", 4, "rework", "cancelled", 80.0),
        ] {
            insert(&db, agent, repo, issue, trigger, state, at).await;
        }
        sqlx::query("insert into runs (agent, workspace_user) values ('dev', 'pool1')").execute(&db).await.unwrap(); // a chat's: no item
        let last: HashMap<_, _> = past_runs(&db).await.unwrap().into_iter().map(|r| ((r.repo, r.number, r.agent), r.started)).collect();
        let key = |repo: &str, number, agent: &str| (repo.to_string(), number, agent.to_string());
        assert_eq!(last.len(), 4);
        assert_eq!(last[&key("o/r", 1, "dev")], 30, "the latest, whatever the state or the order, and not the interrupted one after it");
        assert_eq!(last[&key("o/r", 1, "rev")], 50, "another Agent's Run is its own");
        assert!(!last.contains_key(&key("o/r", 2, "dev")), "an interrupted Run alone: the Agent has not run here");
        assert!(!last.contains_key(&key("o/r", 4, "dev")), "a cancelled Run alone: the Rework it was started for is still owed");
        assert_eq!(last[&key("o/r", 3, "dev")], 60);
        // Cycles: the failed and the cancelled one count (and the other pull requests', the review and the interrupted do not), and a Run in the assignment's second does not.
        assert_eq!(reworks(&db, "o/r", 1, 0).await.unwrap(), 2);
        assert_eq!(reworks(&db, "o/r", 1, 25).await.unwrap(), 1);
        assert_eq!(reworks(&db, "o/r", 1, 30).await.unwrap(), 0);
        assert_eq!((reworks(&db, "o/r", 2, 0).await.unwrap(), reworks(&db, "o/r", 3, 59).await.unwrap(), reworks(&db, "o/r", 3, 60).await.unwrap()), (0, 1, 0));
        assert_eq!(reworks(&db, "o/r", 4, 0).await.unwrap(), 1, "a cancelled Rework still counts toward the cap");
    }

    #[test]
    fn operator_assigned_is_the_latest_assignment_by_the_operator() {
        let assign = |id: i64, by: &str, removed: bool, at: &str| json!({ "id": id, "type": "assignees", "user": { "login": by }, "removed_assignee": removed, "created_at": at });
        let timeline = [assign(1, "dev", false, "t1"), assign(2, "op", false, "t2"), assign(3, "op", true, "t3"), json!({ "id": 4, "type": "comment", "user": { "login": "op" }, "created_at": "t4" })];
        assert_eq!(operator_assigned(&timeline, "op"), Some("t2"), "not an Agent's assignment, a removal or a comment");
        assert_eq!(operator_assigned(&timeline[..1], "op"), None);
        assert_eq!(operator_assigned(&[timeline[1].clone(), assign(5, "op", false, "t5")], "op"), Some("t5"), "the newest");
    }

    /// Merge-queue 07: what makes a pull request's head the Merger's Resolution commit, and not an author's own push (or merge of the base, which has the same shape).
    #[test]
    fn a_resolution_commit_is_the_mergers_merge_commit_made_while_its_run_lasted() {
        let (merger, window) = ("dev2", (100, 160));
        let is = |parents: &[&str], approved: &str, committer: &str, at: i64| made_by_resolution(parents, approved, committer, at, merger, window);
        assert!(is(&["a", "b"], "a", "dev2", 130), "the Merger's merge commit on the approved head, during its Run");
        assert!(is(&["a", "b"], "a", "dev2", 100) && is(&["a", "b"], "a", "dev2", 160), "whole seconds, both ends of the Run included");
        assert!(!is(&["a", "b"], "a", "dev2", 161), "an author's own merge of the base, made after the Run ended, even when the author is the Merger");
        assert!(!is(&["a", "b"], "a", "dev2", 99), "or before it began");
        assert!(!is(&["a", "b"], "a", "dev", 130), "another Agent's or the Operator's merge of the base");
        assert!(!is(&["z", "b"], "a", "dev2", 130), "not on the approved head");
        assert!(!is(&["a"], "a", "dev2", 130), "a plain commit, not a merge");
        assert!(!is(&["a", "b", "c"], "a", "dev2", 130), "an octopus merge");
    }

    #[test]
    fn a_hand_back_is_the_operators_dismissal_that_says_so() {
        let ev = |id: i64, ty: &str, by: &str, body: &str, at: &str| json!({ "id": id, "type": ty, "user": { "login": by }, "body": body, "created_at": at });
        let timeline = [
            ev(1, "dismiss_review", "op", "Hand-back: the Merger pushed no commit.", "t1"),
            ev(2, "dismiss_review", "op", "Hand-back: the Merger's commit is not one Ferromancer merges.", "t2"),
            ev(3, "dismiss_review", "op", "stale, by hand", "t3"),
            ev(4, "dismiss_review", "dev", "Hand-back: not the Operator's", "t4"),
            ev(5, "comment", "op", "Hand-back: a comment", "t5"),
        ];
        assert_eq!(handed_back(&timeline, "op"), Some("t2"), "the newest dismissal by the Operator that begins Hand-back:");
        assert_eq!(handed_back(&timeline[2..], "op"), None);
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
    fn verdicts_are_the_completing_approval_and_any_standing_request_for_changes() {
        let r = |by: &str, state: &str, official: bool, dismissed: bool, at: &str, commit: &str| json!({ "user": { "login": by }, "state": state, "official": official, "dismissed": dismissed, "submitted_at": at, "commit_id": commit });
        let ok = |at: &str, commit: &str| Some((at.to_string(), commit.to_string()));
        assert_eq!(verdicts(&[]), (None, false));
        assert_eq!(verdicts(&[r("rev", "APPROVED", true, false, "t1", "a")]), (ok("t1", "a"), false));
        assert_eq!(verdicts(&[r("rev", "APPROVED", true, false, "t1", "a"), r("rev2", "APPROVED", true, false, "t2", "b")]), (ok("t2", "b"), false), "the latest approval completes it");
        assert_eq!(verdicts(&[r("op", "APPROVED", false, false, "t1", "a")]), (None, false), "not the reviewer team's: no completing approval");
        assert_eq!(verdicts(&[r("rev", "APPROVED", true, true, "t1", "a")]), (None, false), "dismissed");
        assert_eq!(verdicts(&[r("rev", "REQUEST_CHANGES", true, false, "t1", "a"), r("rev2", "APPROVED", true, false, "t2", "b")]), (ok("t2", "b"), true), "rev's latest still asks for changes");
        assert_eq!(verdicts(&[r("rev", "REQUEST_CHANGES", true, false, "t1", "a"), r("rev", "APPROVED", true, false, "t2", "b")]), (ok("t2", "b"), false), "rev approved since");
        assert_eq!(verdicts(&[r("rev", "REQUEST_CHANGES", true, true, "t1", "a"), r("rev2", "APPROVED", true, false, "t2", "b")]), (ok("t2", "b"), false), "the request for changes was dismissed");
        assert_eq!(verdicts(&[r("rev", "APPROVED", true, false, "t1", "a"), r("rev", "COMMENT", true, false, "t2", "b"), r("rev", "REQUEST_REVIEW", true, false, "t3", "b")]).0, ok("t1", "a"), "a comment or a request is no verdict");
        assert!(verdicts(&[r("ann", "REQUEST_CHANGES", false, false, "t1", "a"), r("rev", "APPROVED", true, false, "t2", "a")]).1, "anyone's standing request for changes counts");
    }

    #[test]
    fn approvers_are_the_reviewers_whose_latest_undismissed_verdict_approves() {
        let r = |by: &str, state: &str, dismissed: bool| json!({ "user": { "login": by }, "state": state, "dismissed": dismissed });
        let sorted = |reviews: &[Value]| { let mut a = approvers(reviews); a.sort(); a };
        assert!(sorted(&[]).is_empty());
        assert_eq!(sorted(&[r("rev", "APPROVED", false), r("rev2", "APPROVED", false)]), ["rev", "rev2"], "every named reviewer approved");
        assert_eq!(sorted(&[r("rev", "APPROVED", false)]), ["rev"], "one missing");
        assert!(sorted(&[r("rev", "APPROVED", true)]).is_empty(), "stale: dismissed");
        assert!(sorted(&[r("rev", "APPROVED", false), r("rev", "REQUEST_CHANGES", false)]).is_empty(), "stale: superseded by its request for changes");
        assert_eq!(sorted(&[r("rev", "APPROVED", false), r("rev", "REQUEST_CHANGES", true)]), ["rev"], "a dismissed request for changes supersedes nothing");
        assert_eq!(sorted(&[r("rev", "REQUEST_CHANGES", false), r("rev", "APPROVED", false)]), ["rev"], "approved since");
        assert_eq!(sorted(&[r("rev", "APPROVED", false), r("rev", "COMMENT", false), r("rev", "REQUEST_REVIEW", false)]), ["rev"], "a comment or a request is no verdict");
    }

    #[test]
    fn a_ticket_and_its_reviewers_are_read_as_the_implement_skill_reads_them() {
        assert_eq!(closes("Closes #12\n\nthe change"), Some("12"));
        assert_eq!(closes("the change\n\nCloses #7 and more\nCloses #8"), Some("7"), "the first line that has one");
        assert_eq!(closes("see Closes #7"), None, "at the start of a line");
        assert_eq!(closes("Closes #\nCloses #x"), None, "a number");
        assert_eq!(closes("Closes org/other#7"), None, "the same repository");
        assert_eq!(closes(""), None, "no description");
        let body = "## What to build\n\nA file.\n\n## Reviewers\n\n1. rev2\n2.   rev (first pass)\n   3. nope\nthree. nope\n10. rev3\n\n## Notes\n\n1. not.me\n";
        assert_eq!(reviewers_named(body), ["rev2", "rev", "rev3"], "numbered lines of the section only, the login the first word after the number");
        assert!(reviewers_named("## What to build\n\n1. rev\n").is_empty(), "no section");
        assert!(reviewers_named("## Reviewers\n\nnone yet\n\n## Notes\n").is_empty(), "a section that names no one");
        assert!(reviewers_named("## Reviewers\n\n1. \n2.\n").is_empty(), "numbers with no login");
        assert_eq!(reviewers_named("## Reviewers\r\n\r\n1. rev\r\n"), ["rev"], "CRLF line endings");
        assert_eq!(reviewers_named("## Reviewers\n1. a\n## Reviewers\n1. b\n## X\n1. c\n"), ["a"], "an `## ` line ends the section, as in the skill's range; the heading `## Reviewers` is one");
    }

    /// Merge-queue 06 keeps the Rust parse in step with the `implement` skill's `sed` by running the skill's own pipelines, as they stand in SKILL.md, over the
    /// descriptions and comparing: a change to either that the other does not follow fails here.
    #[test]
    fn the_rust_parse_is_the_skills_sed() {
        let skill = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/nix/skills/implement/SKILL.md")).unwrap();
        // The pipeline after `--jq .body | ` in the first line that starts with `lead`, up to its closing `)`, run over `$BODY`.
        let pipeline = |lead: &str| {
            let line = skill.lines().map(str::trim_start).find(|l| l.starts_with(lead)).unwrap_or_else(|| panic!("no `{lead}` in the skill"));
            let (_, rest) = line.split_once(".body | ").unwrap();
            let rest = rest.strip_suffix(')').unwrap().to_string();
            move |body: &str| {
                let out = std::process::Command::new("sh").args(["-c", &format!("printf %s \"$BODY\" | {rest}")]).env("BODY", body).output().expect("sh not on PATH");
                assert!(out.status.success(), "{rest}: {}", String::from_utf8_lossy(&out.stderr));
                String::from_utf8(out.stdout).unwrap().trim_end().to_string()
            }
        };
        let (sed_closes, sed_reviewers) = (pipeline("TICKET=$(gt pr view"), pipeline("REVIEWERS=$(gt issue view"));
        for body in ["Closes #12\n\nthe change", "the change\n\nCloses #7 and more\nCloses #8", "see Closes #7", "Closes #\nCloses #x\nCloses #5", "", "Closes #3\n"] {
            assert_eq!(closes(body).unwrap_or_default(), sed_closes(body), "{body:?}");
        }
        for body in [
            "## What to build\n\nA file.\n\n## Reviewers\n\n1. rev2\n2.   rev (first pass)\n   3. nope\nthree. nope\n10. rev3\n\n## Notes\n\n1. not.me\n",
            "## What to build\n\n1. rev\n", "## Reviewers\n\nnone yet\n\n## Notes\n", "## Reviewers\n\n1. rev\n2. rev2", "## Reviewers\n1. a\n## Reviewers\n1. b\n## X\n1. c\n", "## Reviewers\n\n1. a, b\n2.c\n", "",
        ] {
            assert_eq!(reviewers_named(body).join(","), sed_reviewers(body), "{body:?}");
        }
    }

    #[test]
    fn closed_by_the_newest_close_or_reopen() {
        let ev = |id: i64, ty: &str| json!({ "id": id, "type": ty });
        assert!(closed(&[ev(1, "comment"), ev(2, "close")]));
        assert!(!closed(&[ev(3, "reopen"), ev(2, "close")]), "by id, not by position");
        assert!(closed(&[ev(2, "reopen"), ev(3, "close")]));
        assert!(!closed(&[ev(1, "comment")]));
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
