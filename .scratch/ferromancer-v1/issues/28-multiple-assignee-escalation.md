# 28: Multiple-assignee Escalation

**What to build:** An item with more than one assignee is not Runnable. Ferromancer comments once ('multiple assignees not allowed') and assigns it to the Operator.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] The evaluator has unit tests for multiple assignees
- [ ] A VM test: an issue with two Agent assignees starts no Run, gets exactly one comment, and ends up assigned to the Operator
- [ ] The Escalation comment isn't repeated on later sweeps
