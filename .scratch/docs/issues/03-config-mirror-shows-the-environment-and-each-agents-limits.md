# 03: Config Mirror shows the environment and each Agent's limits

**What to build:** An Agent in a Run can read, from the Config Mirror, the values that vary per Ferro and its own limits. A new `ENVIRONMENT.md` holds the Ferro-wide values. Each Agent's page gains its limits, so a Planner can also see which Agent can afford a heavy ticket. All of it is generated from the Ferro's Nix config, regenerated on every pass like the rest of the mirror, and holds no key, key file path or token. See the spec's "Config Mirror additions".

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] `ENVIRONMENT.md` shows the Gitea root URL, the org, the global concurrent-Run cap, the chat idle time, the transcript retention days, and the state, Workspaces and Nix store volume sizes, each with one line on what it means for a Run.
- [ ] Each Agent page additionally shows: model, thinking level (or Pi's default), daily cost cap (or none), Run timeout, per-Agent concurrency cap (or none: only the global cap), and whether it is chatable.
- [ ] `AGENTS.md` links to `ENVIRONMENT.md`.
- [ ] Eval assertions (the existing assertion check) on a sample config: `ENVIRONMENT.md` shows the configured values; an Agent page shows its configured limits and the "none" forms for null ones.
- [ ] Eval assertion: no mirror file contains any provider key file path, the Operator password file path, the web search key file path, or the secrets directory.
- [ ] Boot check: one assertion that a Run reads `ENVIRONMENT.md` from the mirror from inside its Workspace (through Gitea, as a Run would), extending the existing check that reads the mirror or lists a Run's skills.
- [ ] The scenario tier stays green unchanged (the new files ride the existing regeneration and repair path).
