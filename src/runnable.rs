//! The Runnable evaluator: a pure function from a snapshot of Gitea and the current Claims to what may start now.
use std::collections::{BTreeMap, HashMap, HashSet};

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
    /// Edits that add no timeline event, as (Gitea timestamp, editor), read with `events`: an edited comment's `updated_at` with its poster (only the poster edits it,
    /// short of an admin), and the item's own `updated_at` with an empty editor, as Gitea records no one for a body edit (its content history is session-only, not in the API).
    pub edits: Vec<(String, String)>,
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
    /// As `Issue::edits`, read with `events`.
    pub edits: Vec<(String, String)>,
    /// When the newest review request (or withdrawal of one) on it happened, seconds since the epoch, 0 if never, read with `events`.
    pub last_request: i64,
    /// The head commit.
    pub head: String,
    /// The base branch.
    pub base: String,
    /// Its completing approval, the latest undismissed official approval (the reviewer team's), as (when it was submitted, RFC 3339; the commit it was given on).
    pub approved: Option<(String, String)>,
    /// Some reviewer's latest undismissed review requests changes, whoever came after it.
    pub rejected: bool,
    /// The reviewers with a standing approval: each one's latest undismissed review, of those that approve or request changes, approves.
    pub approvers: Vec<String>,
    /// The logins in its ticket's `## Reviewers` (the ticket is the `Closes #n` of its description, `scheduler::ticket_reviewers`), in order. Read only for a pull request
    /// that meets every other entry condition of the Merge Queue (`eligible`), else empty; empty too when it has no ticket, the ticket no such section, or the section no one.
    pub ticket_reviewers: Vec<String>,
    /// A Resolution whose Run ended without Ferromancer acting on it (it was interrupted or cancelled after the Merger pushed, `scheduler::unsettled`), as (the Run's id, the Merger):
    /// the pull request is still at the front of its Merge Queue, with no Claim, though its head has moved off the approved commit. Read only where `eligible` would hold but for that.
    pub unsettled: Option<(i64, String)>,
    /// When the Merger last handed it back (`scheduler::handed_back`: the Operator's dismissal of its approvals, in the timeline), seconds since the epoch, while it has
    /// no standing approval again; read with `events`, so a restart loses nothing.
    pub handed_back: Option<i64>,
    /// Rework cycles used since the Operator last assigned someone to it (Ferro's own Escalation counts): its Rework Runs that started after that, whichever Agent,
    /// not counting interrupted ones (they were cut short; every other state used its cycle). So the Operator handing the pull request back gives its author a fresh budget.
    /// Read from the `runs` table with `events` (`scheduler::reworks`), 0 when they are not read; a restart loses nothing.
    pub reworks: usize,
}

/// Rework cycles a pull request gets before it is Escalated: the cap-th Rework Run is the last, and the next request-changes review is not met with a Run.
pub const REWORK_CAP: usize = 3;

/// Seconds a pull request's review requests must have been quiet before a review Run starts on it. Gitea adds the requests of one call (`gt pr create --reviewer a,b`)
/// one at a time and shows no mark of where such a batch ends, so a sweep in between sees only the first reviewers (ticket 96). Event times are whole seconds, so the quiet is at least one second short of this; the gap between two requests of one call is milliseconds.
/// A request set that is still short after the quiet (the implementer died between two requests, or asked for too few) starts the reviews there are; what catches it is
/// the Merge Queue, which admits a pull request only once every reviewer its ticket names has approved, and Escalates one that is short with no request open (merge-queue 06).
pub const REQUESTS_SETTLE: i64 = 5;

/// The latest Task Run of an Agent on an item that was neither interrupted nor cancelled (either was cut short, so a Rework it was started for is still owed),
/// as read from the `runs` table (`scheduler::last_runs`): one per Agent and item.
pub struct PastRun {
    /// `org/name`.
    pub repo: String,
    pub number: i64,
    pub agent: String,
    /// When it started, whole seconds like Gitea's review times, since the epoch.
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
    /// A pull request's head branch; empty for an issue.
    pub branch: &'a str,
    /// A pull request's base branch and head commit, which a Resolution is told; empty otherwise.
    pub base: &'a str,
    pub head: &'a str,
    /// A Rework owed because the Merger handed the pull request back, not because a reviewer requested changes.
    pub handed_back: bool,
    /// The newest event id on its timeline, which is what a progress mark for this Run records.
    pub seen: i64,
    /// The newest edit stamp (`Issue::edits`), recorded with `seen`; empty when none was read.
    pub edited: String,
}

/// Whether a Run that ended in `state` leaves a progress mark. `interrupted` (Ferro restarted under it, ticket 35, or its Agent ran out of usage,
/// `Supervisor::drive`) and `cancelled` (the Operator
/// stopped it, ticket 42) do not: both were cut short, so the Agent has not yet failed to make progress. A cancel is a restart: an item still
/// Runnable starts a fresh Run at the next sweep, and the Operator stops it for good by unassigning it. A timeout is not an interruption: the
/// Agent used its whole time and the item is unchanged.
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

/// When each Agent's latest Run on each item started.
fn last_runs(runs: &[PastRun]) -> HashMap<(String, i64, String), i64> {
    runs.iter().map(|r| ((r.repo.clone(), r.number, r.agent.clone()), r.started)).collect()
}

/// When a Rework became owed on `p` and whether the Merger's Hand-back is why: the newer of the latest request for changes and the Hand-back.
fn owed(p: &Pull) -> Option<(i64, bool)> {
    [p.changes_requested.map(|at| (at, false)), p.handed_back.map(|at| (at, true))].into_iter().flatten().max()
}

/// The Agent a Rework is owed to, and whether it is for a Hand-back: the pull request's one assignee, an Agent of any Role (its author: Agents assign their own pull requests
/// to themselves), when the latest official review requests changes or the Merger handed it back (`owed`) after that Agent's last Run on it. Whether it may start (Claim,
/// availability, the cap) is for the caller.
fn rework_due<'a>(p: &'a Pull, is_agent: impl Fn(&str) -> bool, last_runs: &HashMap<(String, i64, String), i64>) -> Option<(&'a String, bool)> {
    match (p.assignees.as_slice(), owed(p)) {
        ([agent], Some((at, back))) if is_agent(agent) && last_runs.get(&(p.repo.clone(), p.number, agent.clone())).is_none_or(|&run| at > run) => Some((agent, back)),
        _ => None,
    }
}

/// The pull requests whose Rework is due but whose cap is reached, and that nothing holds a Claim on: these are Escalated (`scheduler::escalate`) instead of run.
/// Handing the pull request to the Operator alone ends it, and when the Operator assigns it to an Agent again, `Pull::reworks` starts a fresh count.
pub fn rework_capped<'a>(pulls: &'a [Pull], is_agent: impl Fn(&str) -> bool, runs: &[PastRun], claims: &HashSet<(String, i64)>) -> Vec<(&'a str, i64)> {
    let last_runs = last_runs(runs);
    pulls.iter().filter(|p| !p.draft && !claims.contains(&(p.repo.clone(), p.number)) && rework_due(p, &is_agent, &last_runs).is_some() && p.reworks >= REWORK_CAP)
        .map(|p| (p.repo.as_str(), p.number)).collect()
}

fn seen(events: &[(i64, String)]) -> i64 {
    events.iter().map(|e| e.0).max().unwrap_or(0)
}

fn edited(edits: &[(String, String)]) -> String {
    edits.iter().map(|e| e.0.clone()).max().unwrap_or_default()
}

/// A progress mark: the newest event id seen and the newest edit stamp (empty for a mark from before edits were tracked, which then ignores them).
pub type Marks = HashMap<(String, i64, String), (i64, String)>;

/// The no-progress rule: with a mark (`marks`: (repo, number, Agent) to the newest event id seen when the Agent's last Run ended with the item still Runnable),
/// the item waits for an event after it by someone other than the Agent, or an edit (`Issue::edits`) stamped after the mark's by someone other than the Agent
/// (an unknown editor, a body edit, counts as someone else: the Agent is asleep on the item, and its own edits during a Run are in the mark).
/// The Agent's own comments, labels, pushes and comment edits never count.
/// ponytail: stamps compare as strings, right while Gitea prints one time zone; a DST change in a non-UTC zone can miss or add one wake.
fn changed_by_others(marks: &Marks, repo: &str, number: i64, agent: &str, events: &[(i64, String)], edits: &[(String, String)]) -> bool {
    marks.get(&(repo.to_string(), number, agent.to_string())).is_none_or(|(mark, stamp)| {
        events.iter().any(|(id, by)| id > mark && by != agent) || !stamp.is_empty() && edits.iter().any(|(at, by)| at > stamp && by != agent)
    })
}

/// What may start now (`items`) and the Agents whose own cap held back even their oldest item (`capped`): an idle Chat Run of one of those may be
/// the only thing holding its item back, so the sweep ends it early (`Supervisor::end_idle_chats`, ticket 98).
pub struct Startable<'a> {
    pub items: Vec<Runnable<'a>>,
    pub capped: HashSet<&'a str>,
}

/// An open issue with exactly one assignee who is an available (healthy, unpaused) Agent, no open blockers, no open closing pull request and no Claim; an open, non-draft
/// pull request whose first pending reviewer Agent (`Pull::reviewers` is in request order) is available and has no Claim; an open, non-draft pull request
/// whose one assignee is an available Agent of any Role with no Claim, when the latest official review requests changes and was submitted after that Agent's
/// last Run on the pull request (see `last_runs`, over `runs`), which goes before a review of it, unless the pull request has used its `REWORK_CAP` Rework cycles:
/// then nothing starts on it (see `rework_capped`). Oldest first (by creation of the item; ties by repo and number), and no Agent more than its `cap` of Runs at once, counting `live` ones.
/// An item with several assignees, one an Agent, starts nothing (see `escalations`).
/// A pull request in `conflicted` (the front of a Merge Queue that conflicts with its base) starts the `merger`'s Resolution, trigger `resolve`, when it is available and has no Claim.
/// None of the others starts for an Agent whose progress mark (`marks`, see `changed_by_others`) has not been passed by someone else.
/// A review waits until the pull request's requests have been quiet for `REQUESTS_SETTLE` seconds of `now` (seconds since the epoch), so the reviewers it sees are all of them.
/// A Run on the pull request's issue does not count: it has another number, and began before the pull request existed.
pub fn runnable<'a>(
    issues: &'a [Issue],
    pulls: &'a [Pull],
    is_agent: impl Fn(&str) -> bool,
    is_reviewer: impl Fn(&str) -> bool,
    runs: &[PastRun],
    marks: &Marks,
    claims: &HashSet<(String, i64)>,
    unavailable: &HashSet<String>,
    merger: Option<&'a str>,
    conflicted: &HashSet<(String, i64)>,
    now: i64,
    live: &HashMap<String, usize>,
    cap: impl Fn(&str) -> Option<usize>,
) -> Startable<'a> {
    let free = |repo: &String, number| !claims.contains(&(repo.clone(), number));
    let last_runs = last_runs(runs);
    let mut out: Vec<(&str, Runnable)> = vec![];
    for i in issues.iter().filter(|i| i.open && i.open_blockers == 0 && i.closing_pulls == 0 && free(&i.repo, i.number)) {
        if let [agent] = i.assignees.as_slice() {
            if is_agent(agent) && !unavailable.contains(agent) && changed_by_others(marks, &i.repo, i.number, agent, &i.events, &i.edits) {
                out.push((&i.created, Runnable { repo: &i.repo, number: i.number, title: &i.title, url: &i.url, agent, trigger: "issue", branch: "", base: "", head: "", handed_back: false, seen: seen(&i.events), edited: edited(&i.edits) }));
            }
        }
    }
    for p in pulls.iter().filter(|p| !p.draft && free(&p.repo, p.number) && !multi(&p.assignees, &is_agent)) {
        let due = rework_due(p, &is_agent, &last_runs);
        if due.is_some() && p.reworks >= REWORK_CAP {
            continue;
        }
        if let Some((agent, handed_back)) = due.filter(|(a, _)| !unavailable.contains(*a) && changed_by_others(marks, &p.repo, p.number, a, &p.events, &p.edits)) {
            out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "rework", branch: &p.branch, base: "", head: "", handed_back, seen: seen(&p.events), edited: edited(&p.edits) }));
            continue;
        }
        if now - p.last_request < REQUESTS_SETTLE {
            continue;
        }
        // Series: an unavailable first reviewer holds the later ones back too.
        if let Some(agent) = p.reviewers.iter().find(|a| is_reviewer(a)).filter(|a| !unavailable.contains(*a) && changed_by_others(marks, &p.repo, p.number, a, &p.events, &p.edits)) {
            out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "review", branch: &p.branch, base: "", head: "", handed_back: false, seen: seen(&p.events), edited: edited(&p.edits) }));
        }
    }
    // A Resolution: the Merger's, on a Merge Queue's front that the sweep found conflicted with its base (ADR 0005). It takes the Merger's pause, health and cap
    // like any Run; no progress mark applies, as an interrupted or cancelled Resolution starts again and any other is acted on when it ends (`scheduler::resolved`).
    for p in pulls.iter().filter(|p| conflicted.contains(&(p.repo.clone(), p.number)) && free(&p.repo, p.number)) {
        if let Some(agent) = merger.filter(|m| !unavailable.contains(*m)) {
            out.push((&p.created, Runnable { repo: &p.repo, number: p.number, title: &p.title, url: &p.url, agent, trigger: "resolve", branch: &p.branch, base: &p.base, head: &p.head, handed_back: false, seen: 0, edited: String::new() }));
        }
    }
    // Oldest item first (spec: by the item's creation, not by when it became Runnable), ties by repo and number so the order never depends on Gitea's listing.
    out.sort_by(|a, b| (a.0, a.1.repo, a.1.number).cmp(&(b.0, b.1.repo, b.1.number)));
    // Per-Agent cap: an Agent's live Runs (`live`, Task and Chat) plus the ones starting from this list stay under it. An Agent at its cap loses its later
    // items here, so they never hold back the next Agent's, and is named in `capped`; the global cap is the Workspace pool's, which the caller meets by starting in this order until it is full.
    let (mut starting, mut capped) = (HashMap::<&str, usize>::new(), HashSet::new());
    let items = out.into_iter().map(|(_, r)| r).filter(|r| {
        let n = starting.entry(r.agent).or_default();
        let full = cap(r.agent).is_some_and(|cap| live.get(r.agent).copied().unwrap_or(0) + *n >= cap);
        *n += usize::from(!full);
        if full && *n == 0 {
            capped.insert(r.agent); // its oldest item, so nothing of its starts: not just the cap filling up with this sweep's own starts
        }
        !full
    }).collect();
    Startable { items, capped }
}

/// Whether `p` meets every entry condition of its repository's Merge Queue (ADR 0005) but the ticket's reviewers (`missing`): open (the snapshot lists only open ones)
/// and not a draft, not assigned to the Operator, with no review request open, no reviewer's latest review requesting changes, and its completing approval given on
/// its current head, so a push after that approval keeps it out until it is approved again. Except while a Run holds a Claim on it (`claimed`): a Resolution's push
/// moves the head away from the approved commit, and the pull request must stay at the front until Ferromancer has acted on it, or the next would merge under it.
/// The same holds for an `unsettled` Resolution, whose Run is over and whose Claim is gone.
pub fn eligible(p: &Pull, operator: &str, claimed: bool) -> bool {
    !p.draft && !p.assignees.iter().any(|a| a == operator) && p.reviewers.is_empty() && !p.rejected && p.approved.as_ref().is_some_and(|(_, commit)| claimed || p.unsettled.is_some() || *commit == p.head)
}

/// The reviewers its ticket names that have no standing approval (ticket 50 had the last reviewer check this; Ferromancer merges now, merge-queue 06). Nothing is named
/// when it has no ticket, the ticket no `## Reviewers` section or the section no one, and then nothing is missing. Logins compare without case, as Gitea's do.
fn missing(p: &Pull) -> Vec<&str> {
    p.ticket_reviewers.iter().map(String::as_str).filter(|n| !p.approvers.iter().any(|a| a.eq_ignore_ascii_case(n))).collect()
}

/// Whether `p` is in its repository's Merge Queue: `eligible`, and every reviewer its ticket names has approved.
fn queued(p: &Pull, operator: &str, claimed: bool) -> bool {
    eligible(p, operator, claimed) && missing(p).is_empty()
}

/// The pull requests that would be in a Merge Queue but for the reviewers their ticket names that have not approved, with those reviewers: each is Escalated
/// (`scheduler::escalate`), as no request is open to wait for (the implementer requested too few, or one was dropped). Not one a Run holds a Claim on.
pub fn short_of_reviewers<'a>(pulls: &'a [Pull], operator: &str, claims: &HashSet<(String, i64)>) -> Vec<(&'a Pull, Vec<&'a str>)> {
    pulls.iter().filter(|p| !claims.contains(&(p.repo.clone(), p.number)) && eligible(p, operator, false))
        .map(|p| (p, missing(p))).filter(|(_, m)| !m.is_empty()).collect()
}

/// Every repository's Merge Queue, derived from the snapshot and the Claims alone (ADR 0004): its queued pull requests, oldest completing approval first (ties by number),
/// whatever their base branch, except that an `unsettled` Resolution goes first, as one a Run holds a Claim on is the front it was: the base must not move under its commit.
/// Ferromancer merges each queue's front, and nothing behind it, so the next never merges ahead of it.
pub fn merge_queues<'a>(pulls: &'a [Pull], operator: &str, claims: &HashSet<(String, i64)>) -> BTreeMap<&'a str, Vec<&'a Pull>> {
    let mut queues: BTreeMap<&str, Vec<&Pull>> = BTreeMap::new();
    for p in pulls.iter().filter(|p| queued(p, operator, claims.contains(&(p.repo.clone(), p.number)))) {
        queues.entry(p.repo.as_str()).or_default().push(p);
    }
    for queue in queues.values_mut() {
        queue.sort_by(|a, b| (a.unsettled.is_none(), a.approved.as_ref().map(|x| &x.0), a.number).cmp(&(b.unsettled.is_none(), b.approved.as_ref().map(|x| &x.0), b.number)));
    }
    queues
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_000;

    fn issue(number: i64) -> Issue {
        Issue { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), open: true, assignees: vec!["dev".into()], open_blockers: 0, closing_pulls: 0, events: vec![], edits: vec![] }
    }

    fn pull(number: i64) -> Pull {
        Pull { repo: "o/r".into(), number, title: "t".into(), url: "u".into(), created: format!("2026-01-0{number}T00:00:00Z"), draft: false, reviewers: vec!["rev".into()], assignees: vec![], branch: "feat".into(), changes_requested: None, events: vec![], edits: vec![], last_request: 0, reworks: 0,
            head: "h".into(), base: "main".into(), approved: None, rejected: false, approvers: vec![], ticket_reviewers: vec![], unsettled: None, handed_back: None }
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
        runnable(issues, pulls, |a| ["dev", "rev", "rev2"].contains(&a), |a| a.starts_with("rev"), &[], &HashMap::new(), &claims, &unhealthy, None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items.iter().map(|r| (r.number, r.trigger)).collect()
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

    /// The reviewer whose review may start, for a pull request with these requested reviewers.
    fn reviewing(reviewers: &[&str], unhealthy: &[&str]) -> Vec<String> {
        let mut p = pull(1);
        p.reviewers = reviewers.iter().map(|r| r.to_string()).collect();
        let unavailable = unhealthy.iter().map(|a| a.to_string()).collect();
        runnable(&[], &[p], |a| a.starts_with("rev"), |a| a.starts_with("rev"), &[], &HashMap::new(), &HashSet::new(), &unavailable, None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items.iter().map(|r| r.agent.to_string()).collect()
    }

    #[test]
    fn reviewers_run_in_series() {
        assert_eq!(reviewing(&["rev", "rev2"], &[]), ["rev"], "two: the first");
        assert_eq!(reviewing(&["rev2", "rev"], &[]), ["rev2"], "request order, not name order");
        assert_eq!(reviewing(&["rev2"], &[]), ["rev2"], "the first approved: the second is next");
        assert_eq!(reviewing(&["rev3"], &[]), ["rev3"], "three, two approved");
        assert_eq!(reviewing(&["op", "rev", "op2", "rev2"], &[]), ["rev"], "humans between do not count");
        assert!(reviewing(&["rev", "rev2"], &["rev"]).is_empty(), "an unavailable first reviewer holds the next back");
        assert_eq!(reviewing(&["rev", "rev2"], &["rev2"]), ["rev"]);
    }

    /// The reviewer whose review may start, for a pull request requesting `reviewers` whose newest request was `ago` seconds before now.
    fn requested(reviewers: &[&str], ago: i64) -> Vec<String> {
        let mut p = pull(1);
        p.reviewers = reviewers.iter().map(|r| r.to_string()).collect();
        p.last_request = NOW - ago;
        runnable(&[], &[p], |a| a.starts_with("rev"), |a| a.starts_with("rev"), &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items.iter().map(|r| r.agent.to_string()).collect()
    }

    #[test]
    fn reviews_wait_for_the_requests_to_land() {
        // `gt pr create --reviewer rev2,rev` is two requests: a sweep between them sees rev2 alone.
        assert!(requested(&["rev2"], 0).is_empty(), "a partial set, the request just landed: wait");
        assert!(requested(&["rev2"], REQUESTS_SETTLE - 1).is_empty(), "and until the quiet has lasted");
        assert!(requested(&["rev2", "rev"], 1).is_empty(), "the whole set too: the sweep cannot tell, so it waits as well");
        assert_eq!(requested(&["rev2", "rev"], REQUESTS_SETTLE), ["rev2"], "quiet long enough: the first");
        assert_eq!(requested(&["rev"], 1_000), ["rev"], "a request that has stood for long");
        // The bound: reviewers that never all arrive do not hold the pull request for ever. After the quiet it starts with the requests there are; once they have
        // approved, the ticket's other reviewers are missing and the Merge Queue Escalates it (`every_reviewer_the_ticket_names_must_have_approved_to_join_the_merge_queue`).
        assert_eq!(requested(&["rev2"], REQUESTS_SETTLE + 60), ["rev2"], "the second never arrived");
        assert_eq!(requested(&["rev"], NOW), ["rev"], "no request event seen (0): nothing to wait for");
    }

    #[test]
    fn a_fresh_request_does_not_hold_back_a_rework() {
        let mut p = pull(1);
        (p.assignees, p.changes_requested, p.last_request) = (vec!["dev".into()], Some(100), NOW);
        let runs = runnable(&[], std::slice::from_ref(&p), |_| true, |a| a == "rev", &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items;
        assert_eq!(runs.iter().map(|r| r.trigger).collect::<Vec<_>>(), ["rework"]);
    }

    fn past(started: i64) -> PastRun {
        PastRun { repo: "o/r".into(), number: 1, agent: "dev".into(), started }
    }

    /// (number, trigger) of what may start for a pull request that `rev` requested changes on at 100, assigned to `dev`, with these past Runs on it.
    fn reworking_after(runs: &[PastRun], f: fn(&mut Pull)) -> Vec<(i64, &'static str)> {
        let mut p = pull(1);
        (p.assignees, p.changes_requested, p.reviewers) = (vec!["dev".into()], Some(100), vec![]);
        f(&mut p);
        runnable(&[], &[p], |a| ["dev", "rev", "own"].contains(&a), |a| a == "rev", runs, &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items.iter().map(|r| (r.number, r.trigger)).collect()
    }

    /// As `reworking_after`, for a pull request whose last Run of `dev` started at `last`.
    fn reworking(last: Option<i64>, f: fn(&mut Pull)) -> Vec<(i64, &'static str)> {
        reworking_after(&last.map(past).into_iter().collect::<Vec<_>>(), f)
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

    /// Ticket merge-queue 05: a Hand-back owes its author a Rework exactly as a request for changes does (a Run of `dev` on it older than the Hand-back, the same cap), and
    /// the Rework is told it is for the Hand-back; a request for changes that is newer than the Hand-back is the reason, as is no Hand-back.
    #[test]
    fn a_hand_back_owes_its_author_a_rework_like_a_request_for_changes() {
        let rework = |runs: &[PastRun], used: usize, f: fn(&mut Pull)| {
            let mut p = pull(1);
            (p.assignees, p.changes_requested, p.handed_back, p.reviewers, p.reworks) = (vec!["dev".into()], None, Some(100), vec![], used);
            f(&mut p);
            let started = runnable(&[], std::slice::from_ref(&p), |a| a != "op", |a| a == "rev", runs, &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items
                .iter().map(|r| (r.trigger, r.handed_back)).collect::<Vec<_>>();
            (started, rework_capped(std::slice::from_ref(&p), |a| a != "op", runs, &HashSet::new()).len())
        };
        assert_eq!(rework(&[], 0, |_| ()), (vec![("rework", true)], 0), "handed back, the author never ran on it");
        assert_eq!(rework(&[past(99)], 0, |_| ()).0, [("rework", true)], "the Hand-back is newer than the author's last Run");
        assert!(rework(&[past(100)], 0, |_| ()).0.is_empty(), "the author's Rework started in the Hand-back's second: it is that Rework");
        assert!(rework(&[past(101)], 0, |_| ()).0.is_empty(), "the author ran after the Hand-back");
        assert!(rework(&[], 0, |p| p.handed_back = None).0.is_empty(), "no Hand-back");
        assert_eq!(rework(&[], 0, |p| p.changes_requested = Some(150)).0, [("rework", false)], "a later request for changes is the reason");
        assert_eq!(rework(&[], 0, |p| p.changes_requested = Some(50)).0, [("rework", true)], "a later Hand-back is");
        assert_eq!(rework(&[], 2, |_| ()).0, [("rework", true)], "two cycles used: the third is a Rework");
        assert_eq!(rework(&[], 3, |_| ()), (vec![], 1), "three used: the next Hand-back is Escalated, not reworked");
        assert!(rework(&[], 0, |p| p.assignees = vec!["op".into()]).0.is_empty(), "already with the Operator");
    }

    /// (what may start, what is Escalated) for a pull request `dev` owes a Rework on (changes requested at 100), with `used` Rework cycles used, `dev`'s last Run started at 30.
    fn capped(used: usize, f: impl Fn(&mut Pull)) -> (Vec<(i64, &'static str)>, Vec<(&'static str, i64)>) {
        let mut p = pull(1);
        (p.assignees, p.changes_requested, p.reviewers, p.reworks) = (vec!["dev".into()], Some(100), vec!["rev".into()], used);
        f(&mut p);
        let (claims, is_agent, runs) = (HashSet::new(), |a: &str| a != "op", [past(30)]);
        let started = runnable(&[], std::slice::from_ref(&p), is_agent, |a| a == "rev", &runs, &HashMap::new(), &claims, &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items;
        let escalated = rework_capped(std::slice::from_ref(&p), is_agent, &runs, &claims).into_iter().map(|(_, n)| ("o/r", n)).collect();
        (started.iter().map(|r| (r.number, r.trigger)).collect(), escalated)
    }

    #[test]
    fn rework_cap() {
        let one = vec![("o/r", 1)];
        assert_eq!(capped(0, |_| ()), (vec![(1, "rework")], vec![]), "no cycle used");
        assert_eq!(capped(2, |_| ()), (vec![(1, "rework")], vec![]), "two used: the third request-changes is still a Rework");
        assert_eq!(capped(3, |_| ()), (vec![], one.clone()), "three used: the fourth request-changes is Escalated, and not even the pending review starts");
        assert_eq!(capped(4, |_| ()).1, one, "more than the cap, as when the cap was lower");
        // Nothing to Escalate when no Rework is due or one cannot start anyway.
        assert!(capped(3, |p| p.changes_requested = None).1.is_empty(), "no request-changes");
        assert!(capped(3, |p| p.changes_requested = Some(25)).1.is_empty(), "stale: the author ran after the review");
        assert!(capped(3, |p| p.assignees = vec!["op".into()]).1.is_empty(), "already with the Operator");
        assert_eq!(capped(3, |p| p.assignees = vec!["own".into()]), (vec![], one.clone()), "an owner's pull request is Escalated like an implementer's");
        assert_eq!(capped(2, |p| p.assignees = vec!["own".into()]), (vec![(1, "rework")], vec![]), "and below the cap it is reworked");
        assert!(capped(3, |p| p.draft = true).1.is_empty(), "draft");
        let mut p = pull(1);
        (p.assignees, p.changes_requested, p.reworks) = (vec!["dev".into()], Some(100), 3);
        assert!(rework_capped(&[p], |a| a == "dev", &[], &HashSet::from([("o/r".to_string(), 1)])).is_empty(), "a Run holds the Claim");
    }

    #[test]
    fn rework_waits_for_its_claim_and_agent() {
        let (mut p, claims, unhealthy) = (pull(1), HashSet::from([("o/r".to_string(), 1)]), HashSet::from(["dev".to_string()]));
        (p.assignees, p.changes_requested, p.reviewers) = (vec!["dev".into()], Some(100), vec![]);
        let go = |claims, unavailable| runnable(&[], std::slice::from_ref(&p), |_| true, |_| false, &[], &HashMap::new(), claims, unavailable, None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items.len();
        assert_eq!((go(&HashSet::new(), &HashSet::new()), go(&claims, &HashSet::new()), go(&HashSet::new(), &unhealthy)), (1, 0, 0), "free, Claimed, unhealthy");
    }

    /// (number, newest event seen) of what may start for issue 1 (agent `dev`) and pull request 2 (reviewer `rev`), both with `events` and `edits`, and a mark at `mark`
    /// (newest event id, newest edit stamp).
    fn marked_edits(mark: Option<(i64, &str)>, events: &[(i64, &str)], edits: &[(&str, &str)]) -> Vec<(i64, i64)> {
        let events: Vec<_> = events.iter().map(|(id, by)| (*id, by.to_string())).collect();
        let edits: Vec<_> = edits.iter().map(|(at, by)| (at.to_string(), by.to_string())).collect();
        let (mut i, mut p) = (issue(1), pull(2));
        (i.events, p.events, i.edits, p.edits) = (events.clone(), events, edits.clone(), edits);
        let marks = mark.into_iter().flat_map(|(m, at)| [(("o/r".to_string(), 1, "dev".to_string()), (m, at.to_string())), (("o/r".to_string(), 2, "rev".to_string()), (m, at.to_string()))]).collect();
        runnable(&[i], &[p], |_| true, |a| a == "rev", &[], &marks, &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items.iter().map(|r| (r.number, r.seen)).collect()
    }

    fn marked(mark: Option<i64>, events: &[(i64, &str)]) -> Vec<(i64, i64)> {
        marked_edits(mark.map(|m| (m, "")), events, &[])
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
    fn edits_wake_unless_the_agents_own() {
        let mark = Some((5, "t5"));
        // Body edits: the item's own `updated_at`, with no known editor.
        assert_eq!(marked_edits(mark, &[(5, "dev")], &[("t7", "")]), [(1, 5), (2, 5)], "the body was edited after the mark: someone else's, for both");
        assert!(marked_edits(mark, &[(5, "dev")], &[("t5", "")]).is_empty(), "the body edit is in the mark: the Agent's own, during its Run");
        assert!(marked_edits(mark, &[(5, "dev")], &[("t3", "")]).is_empty(), "older than the mark");
        // Comment edits: stamped with the poster.
        assert_eq!(marked_edits(mark, &[(5, "dev")], &[("t7", "op")]), [(1, 5), (2, 5)], "the Operator edited their comment after the mark");
        assert_eq!(marked_edits(mark, &[(5, "dev")], &[("t7", "dev")]), [(2, 5)], "dev edited its own comment: no change for dev, one for rev");
        assert_eq!(marked_edits(mark, &[(5, "dev")], &[("t7", "rev")]), [(1, 5)], "rev edited its own comment: no change for rev, one for dev");
        assert!(marked_edits(mark, &[(5, "dev")], &[("t4", "op"), ("t5", "op")]).is_empty(), "edits up to the mark were seen");
        // A mark from before edits were tracked has no stamp: it ignores them, and the next Run records one.
        assert!(marked_edits(Some((5, "")), &[(5, "dev")], &[("t7", "op")]).is_empty());
        assert_eq!(marked_edits(None, &[(5, "dev")], &[("t7", "op"), ("t3", "dev")]), [(1, 5), (2, 5)], "no mark: Runnable, and a Run records the newest stamp");
    }

    #[test]
    fn a_run_records_the_newest_edit_stamp() {
        let mut i = issue(1);
        i.edits = vec![("t3".into(), "".into()), ("t9".into(), "op".into()), ("t4".into(), "dev".into())];
        let issues = [i];
        let got = runnable(&issues, &[], |_| true, |_| false, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items;
        assert_eq!(got[0].edited, "t9");
    }

    #[test]
    fn interrupted_and_cancelled_runs_leave_no_mark() {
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

    /// Numbers that may start for issues assigned to `agents` (item n goes to `agents[n - 1]`), with these live Runs per Agent and these caps.
    fn capped_starts(agents: &[&str], live: &[(&str, usize)], caps: &[(&str, usize)]) -> Vec<i64> {
        let issues: Vec<_> = agents.iter().enumerate().map(|(i, a)| Issue { assignees: vec![a.to_string()], ..issue(i as i64 + 1) }).collect();
        let live = live.iter().map(|(a, n)| (a.to_string(), *n)).collect();
        let cap = |a: &str| caps.iter().find(|c| c.0 == a).map(|c| c.1);
        runnable(&issues, &[], |_| true, |_| false, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &live, cap).items.iter().map(|r| r.number).collect()
    }

    #[test]
    fn oldest_by_creation_then_repo_then_number() {
        let at = |repo: &str, number: i64, created: &str| Issue { repo: repo.into(), created: created.into(), ..issue(number) };
        let issues = [at("o/b", 1, "2026-01-02T00:00:00Z"), at("o/b", 2, "2026-01-01T00:00:00Z"), at("o/a", 9, "2026-01-02T00:00:00Z"), at("o/b", 3, "2026-01-01T00:00:00Z")];
        let order = |issues: &[Issue]| runnable(issues, &[], |_| true, |_| false, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| None).items.iter().map(|r| (r.repo.to_string(), r.number)).collect::<Vec<_>>();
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
        let out = runnable(&issues, std::slice::from_ref(&p), |_| true, |_| true, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &HashMap::new(), |_| Some(1)).items;
        assert_eq!(out.iter().map(|r| (r.number, r.trigger)).collect::<Vec<_>>(), [(1, "review")], "the older review takes dev's only slot");
    }

    /// Ticket 98: the Agent whose own cap dropped an item is named, so the sweep can end its idle Chat Run; and only it, and only when nothing of its starts.
    #[test]
    fn the_cap_names_the_agents_it_held_back() {
        let issues: Vec<_> = ["dev", "dev", "other"].iter().enumerate().map(|(i, a)| Issue { assignees: vec![a.to_string()], ..issue(i as i64 + 1) }).collect();
        let caps = |a: &str| (a != "other").then_some(1);
        let go = |live: &[(&str, usize)]| runnable(&issues, &[], |_| true, |_| false, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), None, &HashSet::new(), NOW, &live.iter().map(|(a, n)| (a.to_string(), *n)).collect(), caps);
        let held = go(&[("dev", 1)]);
        assert_eq!(held.items.iter().map(|r| r.number).collect::<Vec<_>>(), [3], "dev's items are dropped, another Agent's is not");
        assert_eq!(held.capped, HashSet::from(["dev"]));
        let free = go(&[]);
        assert_eq!(free.items.iter().map(|r| r.number).collect::<Vec<_>>(), [1, 3], "cap 1 and nothing live: the oldest, then other's");
        assert!(free.capped.is_empty(), "dev's second item is dropped, but its first starts: the cap holds nothing back");
    }

    /// The numbers in each repo's Merge Queue, front first, for these pull requests (`op` is the Operator).
    fn queues(pulls: &[Pull]) -> Vec<(String, Vec<i64>)> {
        merge_queues(pulls, "op", &HashSet::new()).into_iter().map(|(repo, q)| (repo.to_string(), q.iter().map(|p| p.number).collect())).collect()
    }

    /// Pull request `number` of `o/r`, approved at `at` on its head, with nothing pending: in the queue.
    fn approved(number: i64, at: &str) -> Pull {
        Pull { reviewers: vec![], assignees: vec!["dev".into()], approved: Some((at.into(), "h".into())), ..pull(number) }
    }

    #[test]
    fn the_merge_queue_entry_conditions() {
        let with = |f: fn(&mut Pull)| { let mut p = approved(1, "t1"); f(&mut p); queues(&[p]) };
        let one = vec![("o/r".to_string(), vec![1])];
        assert_eq!(with(|_| ()), one, "open, approved at its head, nothing pending, an Agent's");
        assert_eq!(with(|p| p.assignees.clear()), one, "unassigned: the Operator's own pull request, say");
        assert!(with(|p| p.draft = true).is_empty(), "a draft");
        assert!(with(|p| p.assignees = vec!["op".into()]).is_empty(), "assigned to the Operator (an Escalation)");
        assert!(with(|p| p.assignees.push("op".into())).is_empty(), "the Operator among others");
        assert!(with(|p| p.reviewers = vec!["rev2".into()]).is_empty(), "a review request is open");
        assert!(with(|p| p.reviewers = vec!["ann".into()]).is_empty(), "a human's too");
        assert!(with(|p| p.rejected = true).is_empty(), "a reviewer's latest review requests changes");
        assert!(with(|p| p.approved = None).is_empty(), "no completing approval");
        assert!(with(|p| p.head = "h2".into()).is_empty(), "a push after the approval: out until it is approved again");
        assert_eq!(with(|p| { p.head = "h2".into(); p.approved = Some(("t9".into(), "h2".into())) }), one, "approved again, at the new head");
    }

    /// Pull request 1, approved at its head, whose ticket names `named` and whose standing approvals are `approvers`.
    fn ticketed(named: &[&str], approvers: &[&str]) -> Pull {
        let own = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Pull { ticket_reviewers: own(named), approvers: own(approvers), ..approved(1, "t1") }
    }

    /// Whether `p` is in its Merge Queue, and who it is short of (what its Escalation names).
    fn joining(p: Pull) -> (bool, Vec<String>) {
        let short = short_of_reviewers(std::slice::from_ref(&p), "op", &HashSet::new());
        (!queues(std::slice::from_ref(&p)).is_empty(), short.iter().flat_map(|(_, m)| m.iter().map(|r| r.to_string())).collect())
    }

    /// Merge-queue 06: the ticket's `## Reviewers` are all needed, whoever was requested. Every named reviewer approved joins the queue; one missing keeps it out and
    /// names it for an Escalation, unless a review request is open (it is under review: left alone); no ticket, no section or a section naming no one is today's rule.
    #[test]
    fn every_reviewer_the_ticket_names_must_have_approved_to_join_the_merge_queue() {
        let short = |m: &[&str]| m.iter().map(|r| r.to_string()).collect::<Vec<_>>();
        assert_eq!(joining(ticketed(&["rev2", "rev"], &["rev", "rev2"])), (true, vec![]), "every named reviewer approved");
        assert_eq!(joining(ticketed(&["rev"], &["rev", "rev2"])), (true, vec![]), "an approval nobody named does no harm");
        assert_eq!(joining(ticketed(&["rev2", "rev"], &["rev"])), (false, short(&["rev2"])), "one missing: out of the queue and named");
        assert_eq!(joining(ticketed(&["rev2", "rev", "rev3"], &["rev"])), (false, short(&["rev2", "rev3"])), "each missing one is named, in the ticket's order");
        assert_eq!(joining(ticketed(&["rev2"], &[])), (false, short(&["rev2"])), "none approved (the completing approval is someone's, not a named one's)");
        assert_eq!(joining(ticketed(&["Rev"], &["rev"])), (true, vec![]), "logins compare without case, as Gitea's do");
        // A stale approval is no approval: the scheduler leaves out of `approvers` a dismissed one, and one a request for changes came after.
        assert_eq!(joining(ticketed(&["rev2", "rev"], &["rev2"])), (false, short(&["rev"])), "rev's was dismissed or superseded, so it is not among the approvers");
        // No ticket, no section, a section naming no one: nothing named, today's rule.
        assert_eq!(joining(ticketed(&[], &["rev"])), (true, vec![]), "no ticket, no `## Reviewers` section, or one that names no one");
        // The other entry conditions come first: a pull request still under review, or out of the queue for another reason, is not Escalated for the ticket.
        let with = |f: fn(&mut Pull)| { let mut p = ticketed(&["rev2", "rev"], &["rev"]); f(&mut p); joining(p) };
        assert_eq!(with(|p| p.reviewers = vec!["rev2".into()]), (false, vec![]), "a review request is open: left alone");
        assert_eq!(with(|p| p.rejected = true), (false, vec![]), "a request for changes stands");
        assert_eq!(with(|p| p.head = "h2".into()), (false, vec![]), "pushed since the approval");
        assert_eq!(with(|p| p.draft = true), (false, vec![]), "a draft");
        assert_eq!(with(|p| p.assignees = vec!["op".into()]), (false, vec![]), "already the Operator's: Escalated once is enough");
        // A Claim on it (a Resolution) is not the time to Escalate it.
        let claims = HashSet::from([("o/r".to_string(), 1)]);
        assert!(short_of_reviewers(&[ticketed(&["rev2"], &["rev"])], "op", &claims).is_empty());
    }

    #[test]
    fn a_claimed_pull_request_stays_in_the_queue_whatever_its_head() {
        let moved = Pull { head: "h2".into(), ..approved(1, "t1") };
        let claims = |n: i64| HashSet::from([("o/r".to_string(), n)]);
        assert!(merge_queues(std::slice::from_ref(&moved), "op", &HashSet::new()).is_empty(), "unclaimed, pushed since the approval: out");
        assert_eq!(merge_queues(std::slice::from_ref(&moved), "op", &claims(1)).len(), 1, "a Resolution holds it: its push moved the head");
        assert!(merge_queues(std::slice::from_ref(&moved), "op", &claims(2)).is_empty(), "another item's Claim does not count");
        let rejected = Pull { rejected: true, ..moved };
        assert!(merge_queues(std::slice::from_ref(&rejected), "op", &claims(1)).is_empty(), "a Claim does not put back what is out for another reason");
        // The pushed pull request keeps the front, so the one approved after it waits.
        let pulls = [Pull { head: "h2".into(), ..approved(1, "t1") }, approved(2, "t2")];
        assert_eq!(merge_queues(&pulls, "op", &claims(1)).values().next().unwrap().iter().map(|p| p.number).collect::<Vec<_>>(), [1, 2]);
    }

    /// Merge-queue 07: a Resolution whose Run is over with its push unacted on (`Pull::unsettled`) is queued like one with a Claim, whatever its head, and goes first, but
    /// only while it is otherwise eligible; and the ticket's reviewers still apply to it, so one that fell short of them is Escalated, not merged.
    #[test]
    fn an_unsettled_resolution_stays_the_front_of_its_queue() {
        let unsettled = |p: Pull| Pull { head: "h2".into(), unsettled: Some((7, "dev2".into())), ..p };
        let order = |pulls: &[Pull]| merge_queues(pulls, "op", &HashSet::new()).values().next().map(|q| q.iter().map(|p| p.number).collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!(order(&[unsettled(approved(1, "t1"))]), [1], "its Run is over, its Claim is gone, its head moved: still queued");
        assert!(order(&[Pull { head: "h2".into(), ..approved(1, "t1") }]).is_empty(), "the same pull request without an unsettled Resolution is out: a push after approval");
        assert_eq!(order(&[approved(1, "t1"), unsettled(approved(2, "t2"))]), [2, 1], "it goes first, though approved after: the base must not move under its commit");
        assert!(order(&[unsettled(Pull { rejected: true, ..approved(1, "t1") })]).is_empty(), "out for another reason stays out");
        assert!(order(&[unsettled(Pull { reviewers: vec!["rev".into()], ..approved(1, "t1") })]).is_empty(), "a review request is open");
        assert!(order(&[unsettled(Pull { assignees: vec!["op".into()], ..approved(1, "t1") })]).is_empty(), "Escalated");
        let short = |p: Pull| short_of_reviewers(std::slice::from_ref(&p), "op", &HashSet::new()).len();
        assert_eq!(short(unsettled(ticketed(&["rev2", "rev"], &["rev"]))), 1, "a named reviewer missing: Escalated naming them, as any other");
        assert_eq!(short(unsettled(ticketed(&["rev2", "rev"], &["rev", "rev2"]))), 0, "every named reviewer approved: nothing to Escalate, so it settles");
        assert_eq!(order(&[unsettled(ticketed(&["rev2", "rev"], &["rev", "rev2"]))]), [1]);
    }

    /// (number, trigger, agent) of what may start when the pull requests of `conflicted` are conflicted fronts and `dev2` is the Merger (or nobody).
    fn resolving(pulls: &[Pull], conflicted: &[i64], merger: Option<&str>, claims: &[i64], unavailable: &[&str], cap: Option<usize>, live: usize) -> Vec<(i64, &'static str, String)> {
        let conflicted = conflicted.iter().map(|n| ("o/r".to_string(), *n)).collect();
        let claims = claims.iter().map(|n| ("o/r".to_string(), *n)).collect();
        let unavailable = unavailable.iter().map(|a| a.to_string()).collect();
        runnable(&[], pulls, |a| a.starts_with("dev"), |_| false, &[], &HashMap::new(), &claims, &unavailable, merger, &conflicted, NOW, &HashMap::from([("dev2".to_string(), live)]), |_| cap)
            .items.iter().map(|r| (r.number, r.trigger, r.agent.to_string())).collect()
    }

    #[test]
    fn a_conflicted_front_starts_the_mergers_resolution_like_any_run() {
        let pulls = [approved(1, "t1"), approved(2, "t2")];
        let go = |claims: &[i64], unavailable: &[&str], cap, live| resolving(&pulls, &[1], Some("dev2"), claims, unavailable, cap, live);
        assert_eq!(go(&[], &[], None, 0), [(1, "resolve", "dev2".to_string())], "the conflicted front, for the Merger: not its author `dev`");
        assert!(resolving(&pulls, &[], Some("dev2"), &[], &[], None, 0).is_empty(), "no conflict, no Resolution");
        assert!(resolving(&pulls, &[1], None, &[], &[], None, 0).is_empty(), "no Merger: nobody to run it");
        assert!(go(&[1], &[], None, 0).is_empty(), "a Claim: it is under way");
        assert_eq!(go(&[2], &[], None, 0).len(), 1, "another item's Claim does not count");
        assert!(go(&[], &["dev2"], None, 0).is_empty(), "the Merger is paused or unhealthy: the repository waits");
        assert!(go(&[], &[], Some(1), 1).is_empty(), "the Merger is at its own cap: it waits");
        assert_eq!(go(&[], &[], Some(2), 1).len(), 1, "below it");
        let run = runnable(&[], &pulls, |_| true, |_| false, &[], &HashMap::new(), &HashSet::new(), &HashSet::new(), Some("dev2"), &HashSet::from([("o/r".to_string(), 1)]), NOW, &HashMap::new(), |_| None).items;
        assert_eq!((run[0].branch, run[0].base, run[0].head), ("feat", "main", "h"), "it is told the branch, the base and the approved head");
    }

    #[test]
    fn the_merge_queue_order_and_grouping() {
        let at = |repo: &str, number: i64, approved_at: &str| Pull { repo: repo.into(), ..approved(number, approved_at) };
        let pulls = [at("o/r", 1, "t3"), at("o/r", 2, "t1"), at("o/s", 3, "t2"), at("o/r", 4, "t1"), Pull { base: "trunk".into(), ..at("o/r", 5, "t2") }];
        let want = vec![("o/r".to_string(), vec![2, 4, 5, 1]), ("o/s".to_string(), vec![3])];
        assert_eq!(queues(&pulls), want, "by approval, not number (ties by number), one queue per repo whatever the base branch");
        let mut reversed = pulls;
        reversed.reverse();
        assert_eq!(queues(&reversed), want, "whatever order Gitea listed them in");
    }
}
