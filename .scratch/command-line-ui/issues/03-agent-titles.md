# 03: Agent Titles

**What to build:** The Operator can give an Agent an optional Title in its Nix config, for example "Lead planner" (see **Title** in GLOSSARY.md: display-only, never a Role). The tree of lights and the `agents` list show it under the Agent's name, falling back to the Role when there is none. Each light's accessible name now carries its state, so state is never only a colour.

**Blocked by:** 02 (the line over the field)

**Status:** ready-for-agent

- [ ] New option `agents.<name>.title`: null or string, default null. Its description says it is display-only and grants nothing, and `docs/options.md` is regenerated.
- [ ] The Title reaches the Config Mirror alongside `reportsTo`, and `GET /api/agents` and `GET /api/agents/{name}` return `title` (null when unset).
- [ ] A light and an `agents` row show the Title, or the Role when the Title is null.
- [ ] Each light's accessible name is "name, Title-or-Role: state", with the state being working, idle, paused or broken.
- [ ] A Rust handler test covers `title` in both Agent responses, set and unset. A Nix check shows that a config with `title` set evaluates. The browser check covers the Title, the Role fallback and the accessible names.
