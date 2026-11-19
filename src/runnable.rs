//! The Runnable evaluator: a pure function from a snapshot of Gitea and the current Claims to what may start now.
//! Only the issue trigger exists so far (ticket 14); review, rework and no-progress follow in tickets 15, 17 and 18.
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

/// One Task Run that may start now.
pub struct Runnable<'a> {
    pub issue: &'a Issue,
    pub agent: &'a str,
    pub trigger: &'static str,
}

/// An open issue with exactly one assignee who is a healthy Agent, no open blockers and no Claim. Oldest first.
pub fn runnable<'a>(issues: &'a [Issue], is_agent: impl Fn(&str) -> bool, claims: &HashSet<(String, i64)>, unhealthy: &HashSet<String>) -> Vec<Runnable<'a>> {
    let mut out: Vec<_> = issues
        .iter()
        .filter(|i| i.open && i.open_blockers == 0 && !claims.contains(&(i.repo.clone(), i.number)))
        .filter_map(|issue| match issue.assignees.as_slice() {
            [agent] if is_agent(agent) && !unhealthy.contains(agent) => Some(Runnable { issue, agent, trigger: "issue" }),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| a.issue.created.cmp(&b.issue.created));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(number: i64) -> Issue {
        Issue { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), open: true, assignees: vec!["dev".into()], open_blockers: 0 }
    }

    fn numbers(issues: &[Issue], claims: &[(&str, i64)]) -> Vec<i64> {
        numbers_unhealthy(issues, claims, &[])
    }

    fn numbers_unhealthy(issues: &[Issue], claims: &[(&str, i64)], unhealthy: &[&str]) -> Vec<i64> {
        let claims = claims.iter().map(|(r, n)| (r.to_string(), *n)).collect();
        let unhealthy = unhealthy.iter().map(|a| a.to_string()).collect();
        runnable(issues, |a| a == "dev", &claims, &unhealthy).iter().map(|r| r.issue.number).collect()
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
    fn oldest_first() {
        assert_eq!(numbers(&[issue(3), issue(1), issue(2)], &[("o/r", 2)]), [1, 3]);
    }
}
