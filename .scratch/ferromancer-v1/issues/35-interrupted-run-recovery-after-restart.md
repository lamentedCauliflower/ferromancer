# 35: Interrupted-Run recovery after restart

**What to build:** On Ferromancer startup, Runs left running by a crash or restart are marked interrupted. Their Claims are released, a comment is posted on each item, and the items are immediately Runnable again.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] A VM test: restart the service mid-Run, the Run is marked interrupted, the item gets a comment, and a new Run starts
- [ ] The no-progress rule doesn't block re-running an interrupted item
- [ ] No stale Claims remain after startup
- [ ] A Run's unit that outlives its `ferro-run start` (the backend killed or restarted; `systemd-run --wait` dying doesn't stop the unit, and no EXIT trap runs on SIGKILL) is stopped before its pool user is reused: `ferro-run start` refuses or stops any live `ferro-run-*` unit running as that user before it wipes the Workspace, so two Runs never share a uid and a wipe never runs under a live Run (found reviewing ticket 83)
