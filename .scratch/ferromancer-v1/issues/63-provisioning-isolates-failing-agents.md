# 63: Provisioning isolates failing Agents

**What to build:** A provisioning error for one Agent marks that Agent unhealthy, with the reason, and the others are provisioned normally. Today one failing Agent makes the whole provisioning loop retry forever, leaving every Agent unprovisioned. Per-Agent health is the state the spec's agents_state table and ticket 16 build on. Found while reviewing ticket 08.

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** ready-for-agent

- [ ] One Agent whose provisioning fails doesn't stop the others being provisioned
- [ ] The failing Agent is recorded as unhealthy with a readable reason, and retried periodically
- [ ] When the cause is fixed, the Agent becomes healthy without a restart
- [ ] A VM test forces one Agent to fail, e.g. a username already taken by a non-Agent user, and asserts the rest are fine
