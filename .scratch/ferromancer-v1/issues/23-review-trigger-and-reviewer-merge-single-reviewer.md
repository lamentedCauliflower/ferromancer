# 23: Review trigger and reviewer merge (single reviewer)

**What to build:** An open pull request requesting review from a reviewer Agent is Runnable for that reviewer. The Workspace is seeded at the pull request's head. The reviewer approves and merges, or requests changes.

**Blocked by:** 10 (Protect main on new repos), 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] The evaluator has unit tests for the review trigger
- [ ] The review Workspace has the pull request's head checked out
- [ ] A VM test: an implementer opens a pull request requesting a reviewer, the reviewer's fake Pi approves and merges, and the linked issue closes
- [ ] A Claim prevents a second review Run on the same pull request while one is active
