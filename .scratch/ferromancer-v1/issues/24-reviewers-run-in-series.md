# 24: Reviewers run in series

**What to build:** When several reviewers are requested, only the first still-pending reviewer, in request order, is Runnable. The approval that satisfies the required approvals merges.

**Blocked by:** 23 (Review trigger and reviewer merge (single reviewer))

**Status:** ready-for-agent

- [ ] The evaluator has unit tests for review order with two and three reviewers
- [ ] A VM test with two reviewers: the second reviewer's Run starts only after the first approves, and the second merges
- [ ] Earlier reviewers approve without merging when more approvals are required
