//! The Runnable evaluator: a pure function from a snapshot of Gitea and the current Claims to what may start now.
//! The issue, review and rework triggers exist so far; no-progress follows.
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
}

/// An open issue with exactly one assignee who is an available (healthy, unpaused) Agent, no open blockers, no open closing pull request and no Claim; an open, non-draft
/// pull request whose first pending reviewer Agent (`Pull::reviewers` is in request order) is available and has no Claim; an open, non-draft pull request
/// whose one assignee is an available implementer Agent with no Claim, when the latest official review requests changes and was submitted after that Agent's
/// last Run on the pull request (`last_runs`: (repo, number, Agent) to when it started, seconds since the epoch), which goes before a review of it. Oldest first.
/// A Run on the pull request's issue does not count: it has another number, and began before the pull request existed.
pub fn runnable<'a>(
    issues: &'a [Issue],
    pulls: &'a [Pull],
    is_agent: impl Fn(&str) -> bool,
    is_reviewer: impl Fn(&str) -> bool,
    is_implementer: impl Fn(&str) -> bool,
    last_runs: &HashMap<(String, i64, String), i64>,
    claims: &HashSet<(String, i64)>,
    unavailable: &HashSet<String>,
) -> Vec<Runnable<'a>> {
    let free = |repo: &String, number| !claims.contains(&(repo.clone(), number));
    let mut out: Vec<(&str, Runnable)> = vec![];
    for i in issues.iter().filter(|i| i.open && i.open_blockers == 0 && i.closing_pulls == 0 && free(&i.repo, i.number)) {
        if let [agent] = i.assignees.as_slice() {
            if is_agent(agent) && !unavailable.contains(agent) {
                out.push((&i.created, Runnable { repo: &i.repo, number: i.number, title: &i.title, url: &i.url, agent, trigger: "issue", later: 0, branch: "" }));
            }
        }
    }
    for p in pulls.iter().filter(|p| !p.draft && free(&p.repo, p.number)) {
        if let ([agent], Some(at)) = (p.assignees.as_slice(), p.changes_requested) {
            if is_implementer(agent) && !unavailable.contains(agent) && last_runs.get(&(p.repo.clone(), p.number, agent.clone())).is_none_or(|&run| at > run) {
                out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "rework", later: 0, branch: &p.branch }));
                continue;
            }
        }
        let mut agents = p.reviewers.iter().filter(|a| is_reviewer(a));
        // Series: an unavailable first reviewer holds the later ones back too.
        if let Some(agent) = agents.next().filter(|a| !unavailable.contains(*a)) {
            out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "review", later: agents.count(), branch: &p.branch }));
        }
    }
    out.sort_by(|a, b| a.0.cmp(b.0));
    out.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(number: i64) -> Issue {
        Issue { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), open: true, assignees: vec!["dev".into()], open_blockers: 0, closing_pulls: 0 }
    }

    fn pull(number: i64) -> Pull {
        Pull { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), draft: false, reviewers: vec!["rev".into()], assignees: vec![], branch: "feat".into(), changes_requested: None }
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
        runnable(issues, pulls, |a| ["dev", "rev", "rev2"].contains(&a), |a| a.starts_with("rev"), |a| a == "dev", &HashMap::new(), &claims, &unhealthy).iter().map(|r| (r.number, r.trigger)).collect()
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
        runnable(&[], &[p], |a| a.starts_with("rev"), |a| a.starts_with("rev"), |_| false, &HashMap::new(), &HashSet::new(), &unavailable).iter().map(|r| (r.agent.to_string(), r.later)).collect()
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
        runnable(&[], &[p], |a| ["dev", "rev"].contains(&a), |a| a == "rev", |a| a == "dev", &last_runs, &HashSet::new(), &HashSet::new()).iter().map(|r| (r.number, r.trigger)).collect()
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
        let go = |claims, unavailable| runnable(&[], std::slice::from_ref(&p), |_| true, |_| false, |a| a == "dev", &HashMap::new(), claims, unavailable).len();
        assert_eq!((go(&HashSet::new(), &HashSet::new()), go(&claims, &HashSet::new()), go(&HashSet::new(), &unhealthy)), (1, 0, 0), "free, Claimed, unhealthy");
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
