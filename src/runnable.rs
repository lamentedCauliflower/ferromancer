//! The Runnable evaluator: a pure function from a snapshot of Gitea and the current Claims to what may start now.
use std::collections::{HashMap, HashSet};

pub struct Issue {
    /// `org/name`.
    pub repo: String,
    pub number: i64,
    pub title: String,
    pub url: String,
    /// RFC 3339, for oldest-first ordering.
    pub created: String,
    pub open: bool,
    pub assignees: Vec<String>,
    /// Blockers that are still open: Gitea's dependency list includes closed ones, the caller filters them.
    pub open_blockers: usize,
    /// Open pull requests, draft or not, that close it: the work continues there.
    pub closing_pulls: usize,
    /// Timeline events as (id, actor), only read for an issue with one Agent assignee. Ids grow with time, so they order events finer than a second.
    pub events: Vec<(i64, String)>,
}

/// An open pull request. Gitea numbers it in the same space as issues, so a Claim on it is keyed like an issue's.
pub struct Pull {
    /// `org/name`.
    pub repo: String,
    pub number: i64,
    pub title: String,
    pub url: String,
    /// RFC 3339, for oldest-first ordering.
    pub created: String,
    pub draft: bool,
    /// Requested reviewers who have not reviewed yet, in request order: Gitea keeps listing one after an approval or a rejection.
    pub reviewers: Vec<String>,
    pub assignees: Vec<String>,
    /// The head branch, which a Rework pushes to.
    pub branch: String,
    /// When the latest official review, if it requests changes (an approval after it cancels it), was submitted: seconds since the epoch.
    pub changes_requested: Option<i64>,
    /// Timeline events as (id, actor), read only when the pull request can have a review or Rework trigger.
    pub events: Vec<(i64, String)>,
    /// When the newest review request (or withdrawal of one) on it happened, seconds since the epoch, 0 if never, read with `events`.
    pub last_request: i64,
    /// When the Operator last assigned someone to it (Ferro's own Escalation counts), seconds since the epoch, 0 if never, read with `events`.
    /// The Rework cap counts only the Rework Runs after this, so the Operator handing the pull request back gives its author a fresh budget.
    pub operator_assigned: i64,
}

/// Rework cycles a pull request gets before it is Escalated: the cap-th Rework Run is the last, and the next request-changes review is not met with a Run.
pub const REWORK_CAP: usize = 3;

/// Seconds a pull request's review requests must have been quiet before a review Run starts on it. Gitea adds the requests of one call (`gt pr create --reviewer a,b`)
/// one at a time and shows no mark of where such a batch ends, so a sweep in between sees only the first reviewers: it would start a later reviewer alone, told its approval
/// completes the review (ticket 96). Event times are whole seconds, so the quiet is at least one second short of this; the gap between two requests of one call is milliseconds.
pub const REQUESTS_SETTLE: i64 = 5;

/// A Task Run that has started on an item, as read from the `runs` table.
pub struct PastRun {
    /// `org/name`.
    pub repo: String,
    pub number: i64,
    pub agent: String,
    /// What started it: issue, review or rework; empty for a Run started by hand.
    pub trigger: String,
    pub state: String,
    /// When it started, seconds since the epoch.
    pub started: i64,
}

/// One Task Run that may start now.
pub struct Runnable<'a> {
    pub repo: &'a str,
    pub number: i64,
    pub title: &'a str,
    pub url: &'a str,
    pub agent: &'a str,
    pub trigger: &'static str,
    /// A review's reviewer Agents still pending after this one: when none, its approval completes the requirement and it merges.
    pub later: usize,
    /// A pull request's head branch; empty for an issue.
    pub branch: &'a str,
    /// The newest event id on its timeline, which is what a progress mark for this Run records.
    pub seen: i64,
}

/// Whether a Run that ended in `state` leaves a progress mark. Only `interrupted` (Ferro restarted under it, ticket 35) does not: it was cut short,
/// so the Agent has not yet failed to make progress. A timeout is not an interruption: the Agent used its whole time and the item is unchanged.
/// `cancelled` (the Operator stopped it, ticket 42) leaves one: the Operator meant "stop working on this", so the item is not Runnable for that Agent
/// again until someone else changes it (the cancel comment is the Agent's own words, as every Ferromancer comment is, so it is no change).
pub fn leaves_mark(state: &str) -> bool {
    matches!(state, "succeeded" | "failed" | "timed_out" | "cancelled")
}

/// More than one assignee with an Agent among them breaks the single-assignee rule (ticket 28). Several humans are their own business.
fn multi(assignees: &[String], is_agent: impl Fn(&str) -> bool) -> bool {
    assignees.len() > 1 && assignees.iter().any(|a| is_agent(a))
}

/// What the Escalation action applies to (`repo`, number): an open issue or pull request with several assignees, one of them an Agent.
/// Such an item is not Runnable, whatever else is pending on it. Handing it to the Operator alone (`scheduler::escalate`) ends the Escalation.
pub fn escalations<'a>(issues: &'a [Issue], pulls: &'a [Pull], is_agent: impl Fn(&str) -> bool) -> Vec<(&'a str, i64)> {
    let issues = issues.iter().filter(|i| i.open && multi(&i.assignees, &is_agent)).map(|i| (i.repo.as_str(), i.number));
    issues.chain(pulls.iter().filter(|p| multi(&p.assignees, &is_agent)).map(|p| (p.repo.as_str(), p.number))).collect()
}

/// When each Agent's latest Run on each item started, whole seconds like Gitea's review times. An interrupted Run (ticket 35) does not count: it was cut short,
/// so a Rework it was started for is still owed.
fn last_runs(runs: &[PastRun]) -> HashMap<(String, i64, String), i64> {
    let mut last = HashMap::new();
    for r in runs.iter().filter(|r| r.state != "interrupted") {
        last.entry((r.repo.clone(), r.number, r.agent.clone())).and_modify(|t| *t = r.started.max(*t)).or_insert(r.started);
    }
    last
}

/// The Agent a Rework is owed to: the pull request's one assignee, an Agent of any Role (its author: Agents assign their own pull requests to themselves), when the latest
/// official review requests changes and was submitted after that Agent's last Run on it. Whether it may start (Claim, availability, the cap) is for the caller.
fn rework_due<'a>(p: &'a Pull, is_agent: impl Fn(&str) -> bool, last_runs: &HashMap<(String, i64, String), i64>) -> Option<&'a String> {
    match (p.assignees.as_slice(), p.changes_requested) {
        ([agent], Some(at)) if is_agent(agent) && last_runs.get(&(p.repo.clone(), p.number, agent.clone())).is_none_or(|&run| at > run) => Some(agent),
        _ => None,
    }
}

/// Rework cycles used since the Operator last assigned the pull request: its Rework Runs that started after that, whichever Agent. Counted from the Runs themselves,
/// so a restart loses nothing. Interrupted ones do not count (they were cut short); every other state does, a cancelled or failed Run having used its cycle.
fn reworks(p: &Pull, runs: &[PastRun]) -> usize {
    runs.iter().filter(|r| r.repo == p.repo && r.number == p.number && r.trigger == "rework" && r.state != "interrupted" && r.started > p.operator_assigned).count()
}

/// The pull requests whose Rework is due but whose cap is reached, and that nothing holds a Claim on: these are Escalated (`scheduler::escalate`) instead of run.
/// Handing the pull request to the Operator alone ends it, and when the Operator assigns it to an Agent again, `Pull::operator_assigned` starts a fresh count.
pub fn rework_capped<'a>(pulls: &'a [Pull], is_agent: impl Fn(&str) -> bool, runs: &[PastRun], claims: &HashSet<(String, i64)>) -> Vec<(&'a str, i64)> {
    let last_runs = last_runs(runs);
    pulls.iter().filter(|p| !p.draft && !claims.contains(&(p.repo.clone(), p.number)) && rework_due(p, &is_agent, &last_runs).is_some() && reworks(p, runs) >= REWORK_CAP)
        .map(|p| (p.repo.as_str(), p.number)).collect()
}

fn seen(events: &[(i64, String)]) -> i64 {
    events.iter().map(|e| e.0).max().unwrap_or(0)
}

/// The no-progress rule: with a mark (`marks`: (repo, number, Agent) to the newest event id seen when the Agent's last Run ended with the item still Runnable),
/// the item waits for an event after it by someone other than the Agent. The Agent's own comments, labels and pushes never count.
fn changed_by_others(marks: &HashMap<(String, i64, String), i64>, repo: &str, number: i64, agent: &str, events: &[(i64, String)]) -> bool {
    marks.get(&(repo.to_string(), number, agent.to_string())).is_none_or(|&mark| events.iter().any(|(id, by)| *id > mark && by != agent))
}

/// An open issue with exactly one assignee who is an available (healthy, unpaused) Agent, no open blockers, no open closing pull request and no Claim; an open, non-draft
/// pull request whose first pending reviewer Agent (`Pull::reviewers` is in request order) is available and has no Claim; an open, non-draft pull request
/// whose one assignee is an available Agent of any Role with no Claim, when the latest official review requests changes and was submitted after that Agent's
/// last Run on the pull request (see `last_runs`, over `runs`), which goes before a review of it, unless the pull request has used its `REWORK_CAP` Rework cycles:
/// then nothing starts on it (see `rework_capped`). Oldest first (by creation of the item; ties by repo and number), and no Agent more than its `cap` of Runs at once, counting `live` ones.
/// An item with several assignees, one an Agent, starts nothing (see `escalations`).
/// None of them starts for an Agent whose progress mark (`marks`, see `changed_by_others`) has not been passed by someone else.
/// A review waits until the pull request's requests have been quiet for `REQUESTS_SETTLE` seconds of `now` (seconds since the epoch), so the reviewers it sees are all of them.
/// A Run on the pull request's issue does not count: it has another number, and began before the pull request existed.
pub fn runnable<'a>(
    issues: &'a [Issue],
    pulls: &'a [Pull],
    is_agent: impl Fn(&str) -> bool,
    is_reviewer: impl Fn(&str) -> bool,
    runs: &[PastRun],
    marks: &HashMap<(String, i64, String), i64>,
    claims: &HashSet<(String, i64)>,
    unavailable: &HashSet<String>,
    now: i64,
    live: &HashMap<String, usize>,
    cap: impl Fn(&str) -> Option<usize>,
) -> Vec<Runnable<'a>> {
    let free = |repo: &String, number| !claims.contains(&(repo.clone(), number));
    let last_runs = last_runs(runs);
    let mut out: Vec<(&str, Runnable)> = vec![];
    for i in issues.iter().filter(|i| i.open && i.open_blockers == 0 && i.closing_pulls == 0 && free(&i.repo, i.number)) {
        if let [agent] = i.assignees.as_slice() {
            if is_agent(agent) && !unavailable.contains(agent) && changed_by_others(marks, &i.repo, i.number, agent, &i.events) {
                out.push((&i.created, Runnable { repo: &i.repo, number: i.number, title: &i.title, url: &i.url, agent, trigger: "issue", later: 0, branch: "", seen: seen(&i.events) }));
            }
        }
    }
    for p in pulls.iter().filter(|p| !p.draft && free(&p.repo, p.number) && !multi(&p.assignees, &is_agent)) {
        let due = rework_due(p, &is_agent, &last_runs);
        if due.is_some() && reworks(p, runs) >= REWORK_CAP {
            continue;
        }
        if let Some(agent) = due.filter(|a| !unavailable.contains(*a) && changed_by_others(marks, &p.repo, p.number, a, &p.events)) {
            out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "rework", later: 0, branch: &p.branch, seen: seen(&p.events) }));
            continue;
        }
        if now - p.last_request < REQUESTS_SETTLE {
            continue;
        }
        let mut agents = p.reviewers.iter().filter(|a| is_reviewer(a));
        // Series: an unavailable first reviewer holds the later ones back too.
        if let Some(agent) = agents.next().filter(|a| !unavailable.contains(*a) && changed_by_others(marks, &p.repo, p.number, a, &p.events)) {
            out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "review", later: agents.count(), branch: &p.branch, seen: seen(&p.events) }));
        }
    }
    // Oldest item first (spec: by the item's creation, not by when it became Runnable), ties by repo and number so the order never depends on Gitea's listing.
    out.sort_by(|a, b| (a.0, a.1.repo, a.1.number).cmp(&(b.0, b.1.repo, b.1.number)));
    // Per-Agent cap: an Agent's live Runs (`live`, Task and Chat) plus the ones starting from this list stay under it. An Agent at its cap loses its later
    // items here, so they never hold back the next Agent's; the global cap is the Workspace pool's, which the caller meets by starting in this order until it is full.
    let mut starting: HashMap<&str, usize> = HashMap::new();
    out.into_iter().map(|(_, r)| r).filter(|r| {
        let n = starting.entry(r.agent).or_default();
        let full = cap(r.agent).is_some_and(|cap| live.get(r.agent).copied().unwrap_or(0) + *n >= cap);
        *n += usize::from(!full);
        !full
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_000;

    fn issue(number: i64) -> Issue {
        Issue { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), open: true, assignees: vec!["dev".into()], open_blockers: 0, closing_pulls: 0, events: vec![] }
    }

    fn pull(number: i64) -> Pull {
        Pull { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), draft: false, reviewers: vec!["rev".into()], assignees: vec![], branch: "feat".into(), changes_requested: None, events: vec![], last_request: 0, operator_assigned: 0 }
    }

    fn numbers(issues: &[Issue], claims: &[(&str, i64)]) -> Vec<i64> {
        numbers_unhealthy(issues, claims, &[])
    }

    fn numbers_unhealthy(issues: &[Issue], claims: &[(&str, i64)], unhealthy: &[&str]) -> Vec<i64> {
        run(issues, &[], claims, unhealthy).iter().map(|r| r.0).collect()
    }

    /// (number, trigger) of what may start. Agents: `dev` (implementer), `rev` and `rev2` (reviewers).
    fn run(issues: &[Issue], pulls: &[Pull], claims: &[(&str, i64)], unhealthy: &[&str]) -> Vec<(i64, &'static str)> {
        let claims = claims.iter().map(|(r, n)| (r.to_string(), *n)).collect();
        let unhealthy = unhealthy.iter().map(|a| a.to_string()).collect();
        runnable(issues, pulls, |a| ["dev", "rev", "rev2"].contains(&a), |a| a.starts_with("rev"), &[], &HashMap::new(), &claims, &unhealthy, NOW, &HashMap::new(), |_| None).iter().map(|r| (r.number, r.trigger)).collect()
    }

    #[test]
    fn issue_rule() {
        let with = |f: fn(&mut Issue)| { let mut i = issue(1); f(&mut i); [i] };
        assert_eq!(numbers(&[issue(1)], &[]), [1], "open, one Agent, no blockers, no Claim");
        assert!(numbers(&with(|i| i.open = false), &[]).is_empty(), "closed");
        assert!(numbers(&with(|i| i.assignees.clear()), &[]).is_empty(), "unassigned");
        assert!(numbers(&with(|i| i.assignees = vec!["op".into()]), &[]).is_empty(), "assignee is not an Agent");
        assert!(numbers(&with(|i| i.assignees.push("op".into())), &[]).is_empty(), "two assignees, one an Agent");
        assert!(numbers(&with(|i| i.assignees.push("dev".into())), &[]).is_empty(), "two assignees");
        assert!(numbers(&with(|i| i.open_blockers = 1), &[]).is_empty(), "open blocker");
        assert!(numbers(&with(|i| i.closing_pulls = 1), &[]).is_empty(), "parked: an open pull request closes it");
        assert_eq!(numbers(&with(|i| i.closing_pulls = 0), &[]), [1], "that pull request closed without merging: Runnable again");
        assert!(numbers(&[issue(1)], &[("o/r", 1)]).is_empty(), "Claimed");
        assert_eq!(numbers(&[issue(1)], &[("o/r", 2), ("x/r", 1)]), [1], "other items' Claims do not count");
    }

    #[test]
    fn multiple_assignees_are_escalated_not_run() { // Agents here: dev, rev, rev2; `op` and `ann` are humans
        let issues = |assignees: &[&str]| { let mut i = issue(1); i.assignees = assignees.iter().map(|a| a.to_string()).collect(); [i] };
        let pulls = |assignees: &[&str]| { let mut p = pull(1); p.assignees = assignees.iter().map(|a| a.to_string()).collect(); [p] };
        let is_agent = |a: &str| ["dev", "rev", "rev2"].contains(&a);
        for assignees in [&["dev", "rev2"][..], &["dev", "ann"], &["dev", "op"]] {
            assert!(numbers(&issues(assignees), &[]).is_empty(), "{assignees:?}: no Run");
            assert_eq!(escalations(&issues(assignees), &[], is_agent), [("o/r", 1)], "{assignees:?}: an Escalation");
            assert!(run(&[], &pulls(assignees), &[], &[]).is_empty(), "{assignees:?}: not even the pending review starts");
            assert_eq!(escalations(&[], &pulls(assignees), is_agent), [("o/r", 1)], "{assignees:?}: a pull request too");
        }
        for assignees in [&["dev"][..], &["op"], &[], &["ann", "op"]] {
            assert!(escalations(&issues(assignees), &pulls(assignees), is_agent).is_empty(), "{assignees:?}: none, or one, or no Agent among them");
        }
        assert_eq!(run(&[], &pulls(&["ann", "op"]), &[], &[]), [(1, "review")], "two humans do not hold a review back");
        let mut closed = issue(1);
        (closed.open, closed.assignees) = (false, vec!["dev".into(), "rev".into()]);
        assert!(escalations(&[closed], &[], is_agent).is_empty(), "closed");
    }

    #[test]
    fn unhealthy_or_paused_agent_is_skipped() { // both are in the scheduler's one `unavailable` set
        assert!(numbers_unhealthy(&[issue(1)], &[], &["dev"]).is_empty());
        assert_eq!(numbers_unhealthy(&[issue(1)], &[], &["other"]), [1]);
    }

    #[test]
    fn review_rule() {
        let with = |f: fn(&mut Pull)| { let mut p = pull(1); f(&mut p); [p] };
        assert_eq!(run(&[], &[pull(1)], &[], &[]), [(1, "review")], "open, one reviewer Agent, no Claim");
        assert!(run(&[], &with(|p| p.draft = true), &[], &[]).is_empty(), "draft");
        assert!(run(&[], &with(|p| p.reviewers.clear()), &[], &[]).is_empty(), "no reviewer requested");
        assert!(run(&[], &with(|p| p.reviewers = vec!["op".into()]), &[], &[]).is_empty(), "reviewer is not an Agent");
        assert!(run(&[], &with(|p| p.reviewers = vec!["dev".into()]), &[], &[]).is_empty(), "Agent is not a reviewer");
        assert_eq!(run(&[], &with(|p| p.reviewers.push("op".into())), &[], &[]), [(1, "review")], "a human alongside does not count");
        assert!(run(&[], &[pull(1)], &[], &["rev"]).is_empty(), "unhealthy reviewer");
        assert!(run(&[], &[pull(1)], &[("o/r", 1)], &[]).is_empty(), "a Claim blocks a second review Run");
        assert_eq!(run(&[], &[pull(1)], &[("o/r", 2), ("x/r", 1)], &[]), [(1, "review")], "other items' Claims do not count");
    }

    /// (reviewer, reviewers after it) of the review that may start, for a pull request with these requested reviewers.
    fn reviewing(reviewers: &[&str], unhealthy: &[&str]) -> Vec<(String, usize)> {
        let mut p = pull(1);
        p.reviewers = reviewers.iter().map(|r| r.to_string()).collect();
        let unavailable = unhealthy.iter().map(|a| a.to_string()).collect();
        runnable(&[], &[p], |a| a.starts_with("rev"), |a| a.starts_with("rev"), &[], &HashMap::new(), &HashSet::new(), &unavailable, NOW, &HashMap::new(), |_| None).iter().map(|r| (r.agent.to_string(), r.later)).collect()
    }

    #[test]
    fn reviewers_run_in_series() {
        let one = |a: &str, later| vec![(a.to_string(), later)];
        assert_eq!(reviewing(&["rev", "rev2"], &[]), one("rev", 1), "two: the first, and a later one follows");
        assert_eq!(reviewing(&["rev2", "rev"], &[]), one("rev2", 1), "request order, not name order");
        assert_eq!(reviewing(&["rev2"], &[]), one("rev2", 0), "the first approved: the second is next, and merges");
        assert_eq!(reviewing(&["rev", "rev2", "rev3"], &[]), one("rev", 2), "three");
        assert_eq!(reviewing(&["rev2", "rev3"], &[]), one("rev2", 1), "three, the first approved");
        assert_eq!(reviewing(&["rev3"], &[]), one("rev3", 0), "three, two approved");
        assert_eq!(reviewing(&["op", "rev", "op2", "rev2"], &[]), one("rev", 1), "humans between do not count");
        assert!(reviewing(&["rev", "rev2"], &["rev"]).is_empty(), "an unavailable first reviewer holds the next back");
        assert_eq!(reviewing(&["rev", "rev2"], &["rev2"]), one("rev", 1));
    }

    /// (reviewer, reviewers after it) of the review that may start, for a pull request requesting `reviewers` whose newest request was `ago` seconds before now.
    fn requested(reviewers: &[&str], ago: i64) -> Vec<(String, usize)> {
        let mut p = pull(1);
        p.reviewers = reviewers.iter().map(|r| r.to_string()).collect();
        p.last_request = NOW - ago;
        runnable(&[], &[p], |a| a.starts_with("rev"), |a| a.starts_with("rev"), &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), NOW, &HashMap::new(), |_| None).iter().map(|r| (r.agent.to_string(), r.later)).collect()
    }

    #[test]
    fn reviews_wait_for_the_requests_to_land() {
        // `gt pr create --reviewer rev2,rev` is two requests: a sweep between them sees rev2 alone, which would be told its approval completes the review.
        assert!(requested(&["rev2"], 0).is_empty(), "a partial set, the request just landed: wait");
        assert!(requested(&["rev2"], REQUESTS_SETTLE - 1).is_empty(), "and until the quiet has lasted");
        assert!(requested(&["rev2", "rev"], 1).is_empty(), "the whole set too: the sweep cannot tell, so it waits as well");
        assert_eq!(requested(&["rev2", "rev"], REQUESTS_SETTLE), [("rev2".to_string(), 1)], "quiet long enough: the first, with the second after it");
        assert_eq!(requested(&["rev"], 1_000), [("rev".to_string(), 0)], "a request that has stood for long");
        // The bound: reviewers that never all arrive do not hold the pull request for ever. After the quiet it starts with the requests there are,
        // which is today's behavior; the reviewer's own check against the ticket's `## Reviewers` (ticket 50) Escalates a set that is short.
        assert_eq!(requested(&["rev2"], REQUESTS_SETTLE + 60), [("rev2".to_string(), 0)], "the second never arrived");
        assert_eq!(requested(&["rev"], NOW), [("rev".to_string(), 0)], "no request event seen (0): nothing to wait for");
    }

    #[test]
    fn a_fresh_request_does_not_hold_back_a_rework() {
        let mut p = pull(1);
        (p.assignees, p.changes_requested, p.last_request) = (vec!["dev".into()], Some(100), NOW);
        let runs = runnable(&[], std::slice::from_ref(&p), |_| true, |a| a == "rev", &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), NOW, &HashMap::new(), |_| None);
        assert_eq!(runs.iter().map(|r| r.trigger).collect::<Vec<_>>(), ["rework"]);
    }

    fn past(trigger: &str, state: &str, started: i64) -> PastRun {
        PastRun { repo: "o/r".into(), number: 1, agent: "dev".into(), trigger: trigger.into(), state: state.into(), started }
    }

    /// (number, trigger) of what may start for a pull request that `rev` requested changes on at 100, assigned to `dev`, with these past Runs on it.
    fn reworking_after(runs: &[PastRun], f: fn(&mut Pull)) -> Vec<(i64, &'static str)> {
        let mut p = pull(1);
        (p.assignees, p.changes_requested, p.reviewers) = (vec!["dev".into()], Some(100), vec![]);
        f(&mut p);
        runnable(&[], &[p], |a| ["dev", "rev", "own"].contains(&a), |a| a == "rev", runs, &HashMap::new(), &HashSet::new(), &HashSet::new(), NOW, &HashMap::new(), |_| None).iter().map(|r| (r.number, r.trigger)).collect()
    }

    /// As `reworking_after`, for a pull request whose last Run of `dev` started at `last`.
    fn reworking(last: Option<i64>, f: fn(&mut Pull)) -> Vec<(i64, &'static str)> {
        reworking_after(&last.map(|t| past("rework", "succeeded", t)).into_iter().collect::<Vec<_>>(), f)
    }

    #[test]
    fn rework_rule() {
        assert_eq!(reworking(None, |_| ()), [(1, "rework")], "changes requested, the author never ran on it");
        assert_eq!(reworking(Some(99), |_| ()), [(1, "rework")], "the review is newer than the author's last Run");
        assert!(reworking(Some(100), |_| ()).is_empty(), "stale: the Run started in the review's second");
        assert!(reworking(Some(101), |_| ()).is_empty(), "stale: the author ran after the review, so it does not re-trigger");
        assert_eq!(reworking(Some(101), |p| p.reviewers = vec!["rev".into()]), [(1, "review")], "stale, and the reviewer is asked again: a review");
        assert!(reworking(None, |p| p.changes_requested = None).is_empty(), "no review asking for changes, or an approval since");
        assert!(reworking(None, |p| p.draft = true).is_empty(), "draft");
        assert!(reworking(None, |p| p.assignees.clear()).is_empty(), "unassigned");
        assert!(reworking(None, |p| p.assignees = vec!["op".into()]).is_empty(), "assignee is not an Agent");
        assert_eq!(reworking(None, |p| p.assignees = vec!["own".into()]), [(1, "rework")], "an owner's pull request, whichever Role: its author reworks it");
        assert!(reworking(None, |p| p.assignees.push("op".into())).is_empty(), "two assignees");
        assert_eq!(reworking(None, |p| p.reviewers = vec!["rev".into()]), [(1, "rework")], "Rework goes before a review of the same pull request");
    }

    #[test]
    fn last_run_skips_interrupted_runs() {
        let key = ("o/r".to_string(), 1, "dev".to_string());
        let last = |runs: &[PastRun]| last_runs(runs).get(&key).copied();
        assert_eq!(last(&[past("issue", "succeeded", 10), past("rework", "failed", 30), past("rework", "cancelled", 20)]), Some(30), "the latest, whatever the state or the order");
        assert_eq!(last(&[past("issue", "succeeded", 10), past("rework", "interrupted", 30)]), Some(10), "an interrupted Run is not the last one");
        assert_eq!(last(&[past("rework", "interrupted", 30)]), None, "an interrupted Run alone: the Agent has not run here");
        let mut other = past("rework", "succeeded", 40);
        other.agent = "rev".into();
        assert_eq!(last(&[past("issue", "succeeded", 10), other]), Some(10), "another Agent's Run does not count");
        // So a Rework a restart cut short is still owed, while one that ran is not.
        assert_eq!(reworking_after(&[past("rework", "interrupted", 101)], |_| ()), [(1, "rework")]);
        assert!(reworking_after(&[past("rework", "failed", 101)], |_| ()).is_empty());
    }

    /// (what may start, what is Escalated) for a pull request `dev` owes a Rework on (changes requested at 100), after Rework Runs started at 10, 20 and 30 in these states.
    fn capped(states: &[&str], f: impl Fn(&mut Pull)) -> (Vec<(i64, &'static str)>, Vec<(&'static str, i64)>) {
        let runs: Vec<_> = states.iter().zip([10, 20, 30]).map(|(s, t)| past("rework", s, t)).collect();
        let mut p = pull(1);
        (p.assignees, p.changes_requested, p.reviewers) = (vec!["dev".into()], Some(100), vec!["rev".into()]);
        f(&mut p);
        let (claims, is_agent) = (HashSet::new(), |a: &str| a != "op");
        let started = runnable(&[], std::slice::from_ref(&p), is_agent, |a| a == "rev", &runs, &HashMap::new(), &claims, &HashSet::new(), NOW, &HashMap::new(), |_| None);
        let escalated = rework_capped(std::slice::from_ref(&p), is_agent, &runs, &claims).into_iter().map(|(_, n)| ("o/r", n)).collect();
        (started.iter().map(|r| (r.number, r.trigger)).collect(), escalated)
    }

    #[test]
    fn rework_cap() {
        let one = vec![("o/r", 1)];
        assert_eq!(capped(&[], |_| ()), (vec![(1, "rework")], vec![]), "no cycle used");
        assert_eq!(capped(&["succeeded", "succeeded"], |_| ()), (vec![(1, "rework")], vec![]), "two used: the third request-changes is still a Rework");
        assert_eq!(capped(&["succeeded"; 3], |_| ()), (vec![], one.clone()), "three used: the fourth request-changes is Escalated, and not even the pending review starts");
        for state in ["failed", "timed_out", "cancelled"] {
            assert_eq!(capped(&["succeeded", "succeeded", state], |_| ()).1, one, "{state} used its cycle");
        }
        assert_eq!(capped(&["succeeded", "interrupted", "succeeded"], |_| ()), (vec![(1, "rework")], vec![]), "an interrupted Run is not a cycle");
        let mut review = past("review", "succeeded", 40);
        let mut other_pull = past("rework", "succeeded", 50);
        (review.agent, other_pull.number) = ("rev".into(), 2);
        let runs = [past("rework", "succeeded", 10), past("rework", "succeeded", 20), review, other_pull, past("issue", "succeeded", 5)];
        assert_eq!(reworks(&pull(1), &runs), 2, "only Rework Runs on this pull request count");
        // Nothing to Escalate when no Rework is due or one cannot start anyway.
        assert!(capped(&["succeeded"; 3], |p| p.changes_requested = None).1.is_empty(), "no request-changes");
        assert!(capped(&["succeeded"; 3], |p| p.changes_requested = Some(25)).1.is_empty(), "stale: the author ran after the review");
        assert!(capped(&["succeeded"; 3], |p| p.assignees = vec!["op".into()]).1.is_empty(), "already with the Operator");
        assert_eq!(capped(&["succeeded"; 3], |p| p.assignees = vec!["own".into()]), (vec![], one.clone()), "an owner's pull request is Escalated like an implementer's");
        assert_eq!(capped(&["succeeded"; 2], |p| p.assignees = vec!["own".into()]), (vec![(1, "rework")], vec![]), "and below the cap it is reworked");
        assert!(capped(&["succeeded"; 3], |p| p.draft = true).1.is_empty(), "draft");
        let runs: Vec<_> = (1..=3).map(|t| past("rework", "succeeded", t)).collect();
        let mut p = pull(1);
        (p.assignees, p.changes_requested) = (vec!["dev".into()], Some(100));
        assert!(rework_capped(&[p], |a| a == "dev", &runs, &HashSet::from([("o/r".to_string(), 1)])).is_empty(), "a Run holds the Claim");
    }

    #[test]
    fn operator_assigning_gives_a_fresh_rework_budget() {
        let at = |t| capped(&["succeeded"; 3], |p| p.operator_assigned = t);
        assert_eq!(at(0).1, [("o/r", 1)], "never reassigned: capped");
        assert_eq!(at(15), (vec![(1, "rework")], vec![]), "after the first cycle: two used, a Rework again");
        assert_eq!(at(30), (vec![(1, "rework")], vec![]), "Runs up to the reassignment second are not counted");
    }

    #[test]
    fn rework_waits_for_its_claim_and_agent() {
        let (mut p, claims, unhealthy) = (pull(1), HashSet::from([("o/r".to_string(), 1)]), HashSet::from(["dev".to_string()]));
        (p.assignees, p.changes_requested, p.reviewers) = (vec!["dev".into()], Some(100), vec![]);
        let go = |claims, unavailable| runnable(&[], std::slice::from_ref(&p), |_| true, |_| false, &[], &HashMap::new(), claims, unavailable, NOW, &HashMap::new(), |_| None).len();
        assert_eq!((go(&HashSet::new(), &HashSet::new()), go(&claims, &HashSet::new()), go(&HashSet::new(), &unhealthy)), (1, 0, 0), "free, Claimed, unhealthy");
    }

    /// (number, newest event seen) of what may start for issue 1 (agent `dev`) and pull request 2 (reviewer `rev`), both with `events` and a mark at `mark`.
    fn marked(mark: Option<i64>, events: &[(i64, &str)]) -> Vec<(i64, i64)> {
        let events: Vec<_> = events.iter().map(|(id, by)| (*id, by.to_string())).collect();
        let (mut i, mut p) = (issue(1), pull(2));
        (i.events, p.events) = (events.clone(), events);
        let marks = mark.into_iter().flat_map(|m| [(("o/r".to_string(), 1, "dev".to_string()), m), (("o/r".to_string(), 2, "rev".to_string()), m)]).collect();
        runnable(&[i], &[p], |_| true, |a| a == "rev", &[], &marks, &HashSet::new(), &HashSet::new(), NOW, &HashMap::new(), |_| None).iter().map(|r| (r.number, r.seen)).collect()
    }

    #[test]
    fn no_progress_rule() {
        assert_eq!(marked(None, &[(5, "dev")]), [(1, 5), (2, 5)], "no mark: no Run of the Agent has ended here");
        assert!(marked(Some(5), &[(3, "op"), (5, "dev")]).is_empty(), "nothing since the mark");
        assert!(marked(Some(5), &[(4, "op"), (5, "dev")]).is_empty(), "someone else's change before the mark was already seen");
        assert!(marked(Some(5), &[]).is_empty(), "no events");
        assert_eq!(marked(Some(5), &[(5, "dev"), (6, "dev")]), [(2, 6)], "changed only by dev: not Runnable for dev, but it is a change by someone else to rev");
        assert_eq!(marked(Some(5), &[(5, "dev"), (6, "rev")]), [(1, 6)], "changed only by rev: not Runnable for rev, but it is a change by someone else to dev");
        assert_eq!(marked(Some(5), &[(5, "dev"), (6, "op")]), [(1, 6), (2, 6)], "the Operator commented since: both are Runnable again");
    }

    #[test]
    fn only_interrupted_runs_leave_no_mark() {
        assert!(["succeeded", "failed", "timed_out", "cancelled"].into_iter().all(leaves_mark));
        assert!(!leaves_mark("interrupted"));
    }

    #[test]
    fn issues_and_pulls_share_the_order() {
        assert_eq!(run(&[issue(3), issue(1)], &[pull(2)], &[], &[]), [(1, "issue"), (2, "review"), (3, "issue")]);
    }

    #[test]
    fn oldest_first() {
        assert_eq!(numbers(&[issue(3), issue(1), issue(2)], &[("o/r", 2)]), [1, 3]);
    }

    /// Numbers that may start for issues assigned to `agents` (item n goes to `agents[n - 1]`), with these live Runs per Agent and these caps.
    fn capped_starts(agents: &[&str], live: &[(&str, usize)], caps: &[(&str, usize)]) -> Vec<i64> {
        let issues: Vec<_> = agents.iter().enumerate().map(|(i, a)| Issue { assignees: vec![a.to_string()], ..issue(i as i64 + 1) }).collect();
        let live = live.iter().map(|(a, n)| (a.to_string(), *n)).collect();
        let cap = |a: &str| caps.iter().find(|c| c.0 == a).map(|c| c.1);
        runnable(&issues, &[], |_| true, |_| false, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), NOW, &live, cap).iter().map(|r| r.number).collect()
    }

    #[test]
    fn oldest_by_creation_then_repo_then_number() {
        let at = |repo: &str, number: i64, created: &str| Issue { repo: repo.into(), created: created.into(), ..issue(number) };
        let issues = [at("o/b", 1, "2026-01-02T00:00:00Z"), at("o/b", 2, "2026-01-01T00:00:00Z"), at("o/a", 9, "2026-01-02T00:00:00Z"), at("o/b", 3, "2026-01-01T00:00:00Z")];
        let order = |issues: &[Issue]| runnable(issues, &[], |_| true, |_| false, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), NOW, &HashMap::new(), |_| None).iter().map(|r| (r.repo.to_string(), r.number)).collect::<Vec<_>>();
        let expected = [("o/b", 2), ("o/b", 3), ("o/a", 9), ("o/b", 1)].map(|(r, n)| (r.to_string(), n));
        assert_eq!(order(&issues), expected, "creation, not number; the same second: repo, then number");
        let mut reversed = issues;
        reversed.reverse();
        assert_eq!(order(&reversed), expected, "whatever order Gitea listed them in");
        // An old pull request goes before newer issues, whatever the trigger.
        let (mut old, new) = (pull(5), issue(6));
        old.created = "2025-12-31T00:00:00Z".into();
        assert_eq!(run(&[new], &[old], &[], &[]), [(5, "review"), (6, "issue")]);
    }

    #[test]
    fn an_agents_cap_counts_its_live_runs_and_the_ones_starting() {
        let none: [(&str, usize); 0] = [];
        assert_eq!(capped_starts(&["dev", "dev", "dev"], &none, &[]), [1, 2, 3], "no cap: the global one only");
        assert_eq!(capped_starts(&["dev", "dev", "dev"], &none, &[("dev", 1)]), [1], "cap 1: the oldest only");
        assert_eq!(capped_starts(&["dev", "dev", "dev"], &none, &[("dev", 2)]), [1, 2]);
        assert!(capped_starts(&["dev", "dev"], &[("dev", 1)], &[("dev", 1)]).is_empty(), "a live Run (a Chat Run counts too) uses the cap");
        assert_eq!(capped_starts(&["dev", "dev", "dev"], &[("dev", 1)], &[("dev", 2)]), [1], "one live, cap 2: room for one");
        assert!(capped_starts(&["dev", "dev"], &[("dev", 3)], &[("dev", 2)]).is_empty(), "over the cap already (a manual start): nothing more");
    }

    #[test]
    fn a_capped_agent_does_not_hold_back_the_others() {
        // 1: dev, 2: dev, 3: dev2, 4: dev, 5: dev2. dev may run one, dev2 two; the global cap is the pool's, met by starting in this order.
        let caps = [("dev", 1), ("dev2", 2)];
        assert_eq!(capped_starts(&["dev", "dev", "dev2", "dev", "dev2"], &[], &caps), [1, 3, 5], "oldest first, each Agent to its cap");
        assert_eq!(capped_starts(&["dev", "dev", "dev2", "dev", "dev2"], &[("dev", 1), ("dev2", 1)], &caps), [3], "dev is full, dev2 has one more");
        // The cap is the Agent's across triggers: a review counts against the same Agent as an issue.
        let mut p = pull(1);
        p.reviewers = vec!["dev".into()];
        let issues = [Issue { created: "2026-02-01T00:00:00Z".into(), ..issue(2) }];
        let out = runnable(&issues, std::slice::from_ref(&p), |_| true, |_| true, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), NOW, &HashMap::new(), |_| Some(1));
        assert_eq!(out.iter().map(|r| (r.number, r.trigger)).collect::<Vec<_>>(), [(1, "review")], "the older review takes dev's only slot");
    }
}
