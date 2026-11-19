# 15: Pi bundle builder

**What to build:** Nix builds, for each Agent, a Pi configuration bundle containing rendered settings and models config, the layered system-prompt slots (Ferro base, Role default, Agent prompt) and tool exclusions. Telemetry, install telemetry and update checks are off. The supervisor points each Run at its Agent's bundle.

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** ready-for-agent

- [ ] Each Agent's bundle reflects its provider, model, thinking level and tool exclusions
- [ ] The system prompt is assembled in the order Ferro base, then Role default, then the Agent's own prompt
- [ ] Telemetry and version checks are disabled
- [ ] Changing an Agent's config changes only that Agent's bundle
