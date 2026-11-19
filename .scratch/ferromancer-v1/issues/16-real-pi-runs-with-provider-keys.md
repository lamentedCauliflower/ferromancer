# 16: Real Pi runs with provider keys

**What to build:** Task Runs use real, pinned Pi in RPC mode with the Agent's bundle. Provider keys from the secrets share are injected as environment variables into the Run's unit only.

**Blocked by:** 07 (Secrets share into the guest), 14 (Sweep starts a Task Run from an assigned issue), 15 (Pi bundle builder), 63 (Provisioning isolates failing Agents)

**Status:** ready-for-agent

- [ ] Pi is pinned through its flake and runs offline with respect to installs
- [ ] A Run's environment contains its provider key, and other Runs and pool users can't see it
- [ ] Manual smoke test: a real model, assigned an issue, posts a sensible comment and the Run records tokens and cost
- [ ] An Agent with a missing key file or an unknown model is marked unhealthy and skipped, not crashing Ferromancer
- [ ] The Run's key is exposed to Pi as `FERRO_API_KEY`, which ticket 15's `models.json` names as `apiKey` for every provider; built-in providers also get their native variable if Pi ignores `models.json` for them (found reviewing ticket 15)
- [ ] Pi's own session files go to the state volume (e.g. `PI_CODING_AGENT_SESSION_DIR`) or are discarded, not left growing in `/run/<pool user>/pi-agent` on tmpfs (RAM); whichever is chosen, the backend's `runs_dir` transcript stays the record (found reviewing ticket 15)
