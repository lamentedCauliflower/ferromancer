# 70: Sweep never blocks on a full Workspace pool

**What to build:** The scheduler, protection and provisioning keep running however many Runs are in progress. Today the loop runs provision, protect, then sweep in sequence. `Supervisor::start` waits for a free Workspace, so once every Workspace is busy the whole loop stalls until a Run ends, which may be hours. A repo created meanwhile keeps its creator's admin and stays unprotected (undoing ticket 68), and unhealthy Agents aren't retried. Found reviewing tickets 14 and 63.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue), 63 (Provisioning isolates failing Agents)

**Status:** ready-for-agent

- [ ] When no Workspace is free, the sweep takes no Claim and starts nothing, and doesn't wait. The item is picked up by a later sweep
- [ ] Protection and provisioning retries run on schedule while every Workspace is busy
- [ ] A VM test fills the pool with long-running fake-Pi Runs, then shows a newly created repo is protected and stripped of creator admin within one sweep
- [ ] No Claim is ever held by an item that has no Run
