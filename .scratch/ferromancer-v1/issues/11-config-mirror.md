# 11: Config Mirror

**What to build:** On every Ferro start, a read-only `config` repository in the org is regenerated from Nix. It holds each Agent's Role, description, prompt, skills, tools and `reportsTo`, plus an `AGENTS.md` index. Agents can read it and file issues to the Operator but cannot change it.

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** ready-for-agent

- [ ] The Config Mirror contains every Agent and no secrets
- [ ] A new commit is made only when the rendered content changes
- [ ] Agents can read the repository but cannot push to it or open pull requests on it
- [ ] Agents can open issues on it
- [ ] A VM test asserts content, the idempotent commit, and the permission refusals
- [ ] The Config Mirror matches what ticket 46's base prompt (`nix/prompts/base.md`) tells Agents: a read-only repository named `config` in the organisation listing every Agent with its Role and description, where Agents can open issues (change requests assigned to the Operator); if the design differs, the prompt is updated in the same commit (found reviewing ticket 46)
