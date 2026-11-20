# 63: Provisioning isolates failing Agents

**What to build:** A provisioning error for one Agent marks that Agent unhealthy, with the reason, and the others are provisioned normally. Today one failing Agent makes the whole provisioning loop retry forever, leaving every Agent unprovisioned. Per-Agent health is the state the spec's agents_state table and ticket 16 build on. Found while reviewing ticket 08.

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** done

- [x] One Agent whose provisioning fails doesn't stop the others being provisioned
- [x] The failing Agent is recorded as unhealthy with a readable reason, and retried periodically
- [x] When the cause is fixed, the Agent becomes healthy without a restart
- [x] A VM test forces one Agent to fail, e.g. a username already taken by a non-Agent user, and asserts the rest are fine
- [ ] Follow-up (found reviewing ticket 43): an Agent with no `agents_state` row yet reads as unhealthy on the Agent page but isn't in the scheduler's unavailable set; make the two agree (e.g. the scheduler treats a missing row as unavailable)
