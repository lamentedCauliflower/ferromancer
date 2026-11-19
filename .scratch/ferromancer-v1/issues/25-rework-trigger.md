# 25: Rework trigger

**What to build:** When a pull request's latest official review requests changes and is newer than the implementer's last Run on it, the pull request is Runnable for its implementer assignee as a Rework. The Workspace is seeded at the pull request's head.

**Blocked by:** 23 (Review trigger and reviewer merge (single reviewer))

**Status:** ready-for-agent

- [ ] The evaluator has unit tests for the Rework trigger, including that a stale request-changes review doesn't re-trigger
- [ ] A VM test: reviewer requests changes, the implementer's Rework Run pushes a fix, review re-runs and merges
- [ ] The Run's trigger kind is recorded as rework
