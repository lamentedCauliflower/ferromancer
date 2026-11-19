# 09: Role teams enforce permissions

**What to build:** Each of the four Roles is an org team with fixed unit permissions covering all repositories. Each Agent is placed in exactly its Role's team. Gitea itself enforces what each Role may do (ADR 0002).

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** ready-for-agent

- [ ] Owner, planner, implementer and reviewer teams exist with the unit permissions defined in the spec
- [ ] A planner's attempt to open a pull request is refused by the API, and AGit pushes are refused too
- [ ] Only owners can create repositories in the org
- [ ] Agents cannot create orgs, and fork-without-limit is disabled
- [ ] A new repository is visible to every Role team without extra steps
- [ ] A VM test asserts each refusal, using the Agents' own tokens
