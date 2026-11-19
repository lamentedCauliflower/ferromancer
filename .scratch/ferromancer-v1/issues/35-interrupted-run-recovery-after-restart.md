# 35: Interrupted-Run recovery after restart

**What to build:** On Ferromancer startup, Runs left running by a crash or restart are marked interrupted. Their Claims are released, a comment is posted on each item, and the items are immediately Runnable again.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] A VM test: restart the service mid-Run, the Run is marked interrupted, the item gets a comment, and a new Run starts
- [ ] The no-progress rule doesn't block re-running an interrupted item
- [ ] No stale Claims remain after startup
