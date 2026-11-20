# 95: Sub-agent spend counts toward the cap

**What to build:** Ticket 18 gives every Agent a `subagent` tool (`@ravshansbox/pi-subagent`), which runs child Pi sessions on the parent's model. Their token usage never appears on the parent Run's RPC stream, so the Run's recorded cost and the daily cost cap (ticket 34) miss it: an Agent can spend without limit through sub-agents. Found reviewing ticket 18.

**Blocked by:** 18 (Default extension set)

**Status:** ready-for-agent

- [ ] A sub-agent's usage is added to its parent Run's recorded tokens and cost (e.g. the extension reports child usage in its tool result details or a custom record the backend reads, or the child runs in RPC mode and the extension forwards usage)
- [ ] The daily cost cap counts it: a VM or real-Pi test where only sub-agent spend crosses the cap pauses the Agent
- [ ] If usage can't be captured reliably, the subagent extension is off by default and the ticket says why
