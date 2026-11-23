# 07: Agents guide

**What to build:** An external agent declaring Agents for an Operator can learn from one guide how an Agent is put together and what it can do. That covers prompt layering, default and added skills, extensions and MCP servers, providers and models, the per-Agent limits, each Role's Gitea powers, and what the Config Mirror publishes about every Agent. Every snippet is an evaluated file. The README map gains the Agents line. See the spec's "declaring Agents" stories.

**Blocked by:** 01 (Options reference generated and kept current), 02 (README becomes a map), 03 (Config Mirror shows the environment and each Agent's limits), 04 (The `ferro` skill)

**Status:** ready-for-agent

- [ ] Explains prompt layering (Ferro base, then the Role's default, then the Agent's own), so an Agent's prompt holds only what is specific to it.
- [ ] Lists each Role's default skills, `ferro` included as present for every Agent, and the three skill sources (GitHub pinned with a hash, built-in, inline).
- [ ] Explains extensions and MCP servers, including that runtime dependencies are refused at build time.
- [ ] Explains providers and models: built-in providers, a custom endpoint, the `<provider>/<model>` form, and the thinking level.
- [ ] Explains the per-Agent limits by effect: the daily cost cap and the pause, the Run timeout, per-Agent concurrency against the global cap, and chat.
- [ ] Summarises what each Role can and cannot do in Gitea, matching ADR 0002, and that `reportsTo` is display-only.
- [ ] Warns that an Agent's prompt and description, along with its limits and model, are published to every Agent through the Config Mirror, so neither may hold a secret.
- [ ] Links the options reference for each option rather than restating it.
- [ ] Every snippet is a file evaluated by the existing assertion check with no failing assertion (one Agent per Role at least, one with a custom endpoint).
- [ ] The README map gains one line for declaring an Agent.
