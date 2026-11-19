# 71: Converge Role teams only on drift

**What to build:** Provisioning changes Gitea teams only when they differ from what they should be. Today `ensure_teams` PATCHes every Role team on each provisioning pass, which now runs on every sweep while any Agent is unhealthy. Re-provisioning healthy Agents every sweep broke a reviewer merge with HTTP 405, and ticket 14's run saw the same 405 once, flakily. The likely cause is Gitea recalculating team repository access on each team update, which briefly drops a reviewer's merge rights. Found reviewing tickets 14 and 63.

**Blocked by:** 63 (Provisioning isolates failing Agents)

**Status:** ready-for-agent

- [ ] A team whose settings already match is not modified, and a drifted one is corrected
- [ ] Team membership changes only when an Agent's Role changed
- [ ] The root cause of the flaky merge 405 is identified and noted in the commit; if it isn't team churn, fix what it is
- [ ] The boot VM test passes 5 consecutive runs, with an Agent kept unhealthy throughout so provisioning runs every sweep
