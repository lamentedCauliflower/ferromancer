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

/// Whether a Run that ended in `state` leaves a progress mark. Only a Run that had its go does: `interrupted` (Ferro restarted under it, ticket 35)
/// and `cancelled` (the Operator stopped it, ticket 42) were cut short, so the Agent has not yet failed to make progress.
/// A timeout is not an interruption: the Agent used its whole time and the item is unchanged.
pub fn leaves_mark(state: &str) -> bool {
    matches!(state, "succeeded" | "failed" | "timed_out")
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
/// whose one assignee is an available implementer Agent with no Claim, when the latest official review requests changes and was submitted after that Agent's
/// last Run on the pull request (`last_runs`: (repo, number, Agent) to when it started, seconds since the epoch), which goes before a review of it. Oldest first.
/// An item with several assignees, one an Agent, starts nothing (see `escalations`).
/// None of them starts for an Agent whose progress mark (`marks`, see `changed_by_others`) has not been passed by someone else.
/// A Run on the pull request's issue does not count: it has another number, and began before the pull request existed.
pub fn runnable<'a>(
    issues: &'a [Issue],
    pulls: &'a [Pull],
    is_agent: impl Fn(&str) -> bool,
    is_reviewer: impl Fn(&str) -> bool,
    is_implementer: impl Fn(&str) -> bool,
    last_runs: &HashMap<(String, i64, String), i64>,
    marks: &HashMap<(String, i64, String), i64>,
    claims: &HashSet<(String, i64)>,
    unavailable: &HashSet<String>,
) -> Vec<Runnable<'a>> {
    let free = |repo: &String, number| !claims.contains(&(repo.clone(), number));
    let mut out: Vec<(&str, Runnable)> = vec![];
    for i in issues.iter().filter(|i| i.open && i.open_blockers == 0 && i.closing_pulls == 0 && free(&i.repo, i.number)) {
        if let [agent] = i.assignees.as_slice() {
            if is_agent(agent) && !unavailable.contains(agent) && changed_by_others(marks, &i.repo, i.number, agent, &i.events) {
                out.push((&i.created, Runnable { repo: &i.repo, number: i.number, title: &i.title, url: &i.url, agent, trigger: "issue", later: 0, branch: "", seen: seen(&i.events) }));
            }
        }
    }
    for p in pulls.iter().filter(|p| !p.draft && free(&p.repo, p.number) && !multi(&p.assignees, &is_agent)) {
        if let ([agent], Some(at)) = (p.assignees.as_slice(), p.changes_requested) {
            if is_implementer(agent) && !unavailable.contains(agent) && last_runs.get(&(p.repo.clone(), p.number, agent.clone())).is_none_or(|&run| at > run)
                && changed_by_others(marks, &p.repo, p.number, agent, &p.events)
            {
                out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "rework", later: 0, branch: &p.branch, seen: seen(&p.events) }));
                continue;
            }
        }
        let mut agents = p.reviewers.iter().filter(|a| is_reviewer(a));
        // Series: an unavailable first reviewer holds the later ones back too.
        if let Some(agent) = agents.next().filter(|a| !unavailable.contains(*a) && changed_by_others(marks, &p.repo, p.number, a, &p.events)) {
            out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "review", later: agents.count(), branch: &p.branch, seen: seen(&p.events) }));
        }
    }
    out.sort_by(|a, b| a.0.cmp(b.0));
    out.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(number: i64) -> Issue {
        Issue { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), open: true, assignees: vec!["dev".into()], open_blockers: 0, closing_pulls: 0, events: vec![] }
    }

    fn pull(number: i64) -> Pull {
        Pull { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), draft: false, reviewers: vec!["rev".into()], assignees: vec![], branch: "feat".into(), changes_requested: None, events: vec![] }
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
        runnable(issues, pulls, |a| ["dev", "rev", "rev2"].contains(&a), |a| a.starts_with("rev"), |a| a == "dev", &HashMap::new(), &HashMap::new(), &claims, &unhealthy).iter().map(|r| (r.number, r.trigger)).collect()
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
        runnable(&[], &[p], |a| a.starts_with("rev"), |a| a.starts_with("rev"), |_| false, &HashMap::new(), &HashMap::new(), &HashSet::new(), &unavailable).iter().map(|r| (r.agent.to_string(), r.later)).collect()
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

    /// (number, trigger) of what may start for a pull request that `rev` requested changes on at 100, assigned to `dev`, whose last Run on it started at `last`.
    fn reworking(last: Option<i64>, f: fn(&mut Pull)) -> Vec<(i64, &'static str)> {
        let mut p = pull(1);
        (p.assignees, p.changes_requested, p.reviewers) = (vec!["dev".into()], Some(100), vec![]);
        f(&mut p);
        let last_runs = last.map(|t| (("o/r".to_string(), 1, "dev".to_string()), t)).into_iter().collect();
        runnable(&[], &[p], |a| ["dev", "rev"].contains(&a), |a| a == "rev", |a| a == "dev", &last_runs, &HashMap::new(), &HashSet::new(), &HashSet::new()).iter().map(|r| (r.number, r.trigger)).collect()
    }

    #[test]
    fn rework_rule() {
        assert_eq!(reworking(None, |_| ()), [(1, "rework")], "changes requested, the implementer never ran on it");
        assert_eq!(reworking(Some(99), |_| ()), [(1, "rework")], "the review is newer than the implementer's last Run");
        assert!(reworking(Some(100), |_| ()).is_empty(), "stale: the Run started in the review's second");
        assert!(reworking(Some(101), |_| ()).is_empty(), "stale: the implementer ran after the review, so it does not re-trigger");
        assert_eq!(reworking(Some(101), |p| p.reviewers = vec!["rev".into()]), [(1, "review")], "stale, and the reviewer is asked again: a review");
        assert!(reworking(None, |p| p.changes_requested = None).is_empty(), "no review asking for changes, or an approval since");
        assert!(reworking(None, |p| p.draft = true).is_empty(), "draft");
        assert!(reworking(None, |p| p.assignees.clear()).is_empty(), "unassigned");
        assert!(reworking(None, |p| p.assignees = vec!["op".into()]).is_empty(), "assignee is not an Agent");
        assert!(reworking(None, |p| p.assignees = vec!["rev".into()]).is_empty(), "assignee is not an implementer");
        assert!(reworking(None, |p| p.assignees.push("op".into())).is_empty(), "two assignees");
                assert_eq!(reworking(None, |p| p.reviewers = vec!["rev".into()]), [(1, "rework")], "Rework goes before a review of the same pull request");
    }

    #[test]
    fn rework_waits_for_its_claim_and_agent() {
        let (mut p, claims, unhealthy) = (pull(1), HashSet::from([("o/r".to_string(), 1)]), HashSet::from(["dev".to_string()]));
        (p.assignees, p.changes_requested, p.reviewers) = (vec!["dev".into()], Some(100), vec![]);
        let go = |claims, unavailable| runnable(&[], std::slice::from_ref(&p), |_| true, |_| false, |a| a == "dev", &HashMap::new(), &HashMap::new(), claims, unavailable).len();
        assert_eq!((go(&HashSet::new(), &HashSet::new()), go(&claims, &HashSet::new()), go(&HashSet::new(), &unhealthy)), (1, 0, 0), "free, Claimed, unhealthy");
    }

    /// (number, newest event seen) of what may start for issue 1 (agent `dev`) and pull request 2 (reviewer `rev`), both with `events` and a mark at `mark`.
    fn marked(mark: Option<i64>, events: &[(i64, &str)]) -> Vec<(i64, i64)> {
        let events: Vec<_> = events.iter().map(|(id, by)| (*id, by.to_string())).collect();
        let (mut i, mut p) = (issue(1), pull(2));
        (i.events, p.events) = (events.clone(), events);
        let marks = mark.into_iter().flat_map(|m| [(("o/r".to_string(), 1, "dev".to_string()), m), (("o/r".to_string(), 2, "rev".to_string()), m)]).collect();
        runnable(&[i], &[p], |_| true, |a| a == "rev", |_| false, &HashMap::new(), &marks, &HashSet::new(), &HashSet::new()).iter().map(|r| (r.number, r.seen)).collect()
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
    fn interrupted_runs_leave_no_mark() {
        assert!(["succeeded", "failed", "timed_out"].into_iter().all(leaves_mark));
        assert!(!leaves_mark("interrupted") && !leaves_mark("cancelled"));
    }

    #[test]
    fn issues_and_pulls_share_the_order() {
        assert_eq!(run(&[issue(3), issue(1)], &[pull(2)], &[], &[]), [(1, "issue"), (2, "review"), (3, "issue")]);
    }

    #[test]
    fn oldest_first() {
        assert_eq!(numbers(&[issue(3), issue(1), issue(2)], &[("o/r", 2)]), [1, 3]);
    }
}
