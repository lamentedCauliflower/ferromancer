# 27: No-progress rule

**What to build:** When a Task Run ends with its item still Runnable, the same Agent is not triggered on that item again until someone other than that Agent changes it. Interrupted Runs are exempt.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] The evaluator has unit tests: an item changed only by the Agent is not Runnable, and one changed by another actor is
- [ ] A VM test: a fake Pi that only comments doesn't loop, and an Operator comment re-triggers it
- [ ] Progress marks are recorded per Agent and item
