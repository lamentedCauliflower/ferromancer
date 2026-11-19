# 68: Agents never hold repo admin

**What to build:** No Agent can weaken a repository's protection. Gitea makes whoever creates an org repo a repo admin (`services/repository/create.go`, "Make creator repo admin"). With `write:repository`, an owner Agent can then edit the `main` protection rule, e.g. add itself to the merge whitelist, or delete it. Today's sweep only creates missing rules, so such a change sticks. That breaks ADR 0002. Found while reviewing tickets 09 and 10.

**Blocked by:** 10 (Protect main on new repos)

**Status:** ready-for-agent

- [ ] The sweep removes any Agent's direct collaborator access on org repos, including the admin access Gitea grants a repo's creator, so Agents act only through their Role team
- [ ] The sweep resets every `main` protection rule to the standard one, recreating it if it was deleted, so any change made between sweeps is undone
- [ ] A VM test: an owner Agent creates a repo, tries to edit and to delete the protection rule, and either is refused or has its change undone within one sweep; it can never merge or push to `main`
- [ ] Operator-made repos and rules follow the same standard, and there is no per-repo opt-out in this ticket
