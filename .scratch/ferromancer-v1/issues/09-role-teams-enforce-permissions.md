# 09: Role teams enforce permissions

**What to build:** Each of the four Roles is an org team with fixed unit permissions covering all repositories. Each Agent is placed in exactly its Role's team. Gitea itself enforces what each Role may do (ADR 0002).

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** ready-for-agent

- [ ] Owner, planner, implementer and reviewer teams exist with the unit permissions defined in the spec
- [ ] A planner's attempt to open a pull request is refused by the API, and AGit pushes are refused too
- [ ] Only owners can create repositories in the org, through the Owners team's `can_create_org_repo`
- [ ] No Agent, owners included, can create a repository in its personal namespace: every Agent's `max_repo_creation` is 0 (it is currently -1 for owners, from ticket 08), and the boot test's owner `/user/repos` success becomes a refusal plus an org-repo success
- [ ] Agent tokens carry only the scopes their Role needs instead of `all`: owner, implementer and reviewer get `write:repository`, `write:issue` and `read:user`; planner gets `write:issue`, `read:repository` and `read:user`; owners also get `write:organization` if repo creation in the org requires it. Existing `all` tokens are re-minted on the next start
- [ ] Agents cannot create orgs, and fork-without-limit is disabled
- [ ] A new repository is visible to every Role team without extra steps
- [ ] A VM test asserts each refusal, using the Agents' own tokens
