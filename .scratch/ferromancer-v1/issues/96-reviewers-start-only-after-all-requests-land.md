# 96: Reviewers start only after all requests land

**What to build:** The implementer requests every reviewer in one `gt pr create --reviewer a,b` call (ticket 49), but Gitea adds the review requests one at a time. A sweep that lands in between sees only some of them, e.g. only the second reviewer, and starts it alone with the prompt "your approval completes the review": the series order is wrong, and with `required_approvals: 1` that reviewer can merge before the other request lands. Found while splitting the sweep check (ticket 93), whose test now pauses the backend around the request to avoid it. Fix it in the product.

**Blocked by:** 93 (Split the sweep check)

**Status:** ready-for-agent

- [ ] The scheduler doesn't start a review Run on a pull request while its review requests may still be landing: e.g. it takes the expected reviewers and their order from the linked ticket's `## Reviewers` section (ticket 48) and waits until all of them are requested, or it requires the request set to be unchanged across two sweeps; pick one and say why
- [ ] A pull request whose reviewers never all arrive doesn't wait forever silently (Escalate, or fall back after a bound)
- [ ] The `review` check's `paused()` workaround around the two-reviewer request is removed and the check still passes 5 times in a row under load (the ticket 84 method)
- [ ] Unit tests in `runnable.rs` for a partial request set
