# 34: Daily cost cap pauses the Agent

**What to build:** Each Agent has a daily cost cap. Cost is accumulated from Pi's usage events. Crossing the cap stops the current Run and pauses the Agent until the next UTC day or until the Operator unpauses it.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] A fake-Pi Run emitting usage past the cap is stopped, and the Agent is marked paused
- [ ] A paused Agent's items aren't Runnable
- [ ] The pause lifts automatically at the next UTC day
- [ ] Costs are recorded per Run
