//! The Runnable evaluator: a pure function from a snapshot of Gitea and the current Claims to what may start now.
//! The issue and review triggers exist so far; rework and no-progress follow.
use std::collections::HashSet;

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
    /// The ref the Workspace is seeded at: the head branch, or `refs/pull/N/head` for an AGit pull request.
    pub head: String,
    /// Requested reviewers who have not reviewed yet: Gitea keeps listing one after an approval or a rejection.
    pub reviewers: Vec<String>,
}

/// One Task Run that may start now.
pub struct Runnable<'a> {
    pub repo: &'a str,
    pub number: i64,
    pub title: &'a str,
    pub url: &'a str,
    /// The pull request's head ref; `None` for an issue.
    pub head: Option<&'a str>,
    pub agent: &'a str,
    pub trigger: &'static str,
}

/// An open issue with exactly one assignee who is a healthy Agent, no open blockers and no Claim; an open, non-draft
/// pull request with exactly one healthy reviewer Agent among its requested reviewers and no Claim. Oldest first.
pub fn runnable<'a>(
    issues: &'a [Issue],
    pulls: &'a [Pull],
    is_agent: impl Fn(&str) -> bool,
    is_reviewer: impl Fn(&str) -> bool,
    claims: &HashSet<(String, i64)>,
    unhealthy: &HashSet<String>,
) -> Vec<Runnable<'a>> {
    let free = |repo: &String, number| !claims.contains(&(repo.clone(), number));
    let mut out: Vec<(&str, Runnable)> = vec![];
    for i in issues.iter().filter(|i| i.open && i.open_blockers == 0 && free(&i.repo, i.number)) {
        if let [agent] = i.assignees.as_slice() {
            if is_agent(agent) && !unhealthy.contains(agent) {
                out.push((&i.created, Runnable { repo: &i.repo, number: i.number, title: &i.title, url: &i.url, head: None, agent, trigger: "issue" }));
            }
        }
    }
    for p in pulls.iter().filter(|p| !p.draft && free(&p.repo, p.number)) {
        let mut agents = p.reviewers.iter().filter(|a| is_reviewer(a));
        if let (Some(agent), None) = (agents.next(), agents.next()) {
            if !unhealthy.contains(agent) {
                out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, head: Some(&p.head), agent, trigger: "review" }));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(b.0));
    out.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(number: i64) -> Issue {
        Issue { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), open: true, assignees: vec!["dev".into()], open_blockers: 0 }
    }

    fn pull(number: i64) -> Pull {
        Pull { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), draft: false, head: "feat".into(), reviewers: vec!["rev".into()] }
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
        runnable(issues, pulls, |a| ["dev", "rev", "rev2"].contains(&a), |a| a.starts_with("rev"), &claims, &unhealthy).iter().map(|r| (r.number, r.trigger)).collect()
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
        assert!(numbers(&[issue(1)], &[("o/r", 1)]).is_empty(), "Claimed");
        assert_eq!(numbers(&[issue(1)], &[("o/r", 2), ("x/r", 1)]), [1], "other items' Claims do not count");
    }

    #[test]
    fn unhealthy_agent_is_skipped() {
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
        assert!(run(&[], &with(|p| p.reviewers.push("rev2".into())), &[], &[]).is_empty(), "two reviewer Agents (series is ticket 24)");
        assert!(run(&[], &[pull(1)], &[], &["rev"]).is_empty(), "unhealthy reviewer");
        assert!(run(&[], &[pull(1)], &[("o/r", 1)], &[]).is_empty(), "a Claim blocks a second review Run");
        assert_eq!(run(&[], &[pull(1)], &[("o/r", 2), ("x/r", 1)], &[]), [(1, "review")], "other items' Claims do not count");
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
