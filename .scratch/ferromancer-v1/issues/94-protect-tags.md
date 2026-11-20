# 94: Protect tags

**What to build:** Branch protection doesn't cover tags. Any Agent with write access to a repo can push or delete tags, including on the read-only Config Mirror (found reviewing ticket 11) and on work repos, where a tag can look like a release the Operator never made. Add a Gitea protected-tag rule (`/repos/{owner}/{repo}/tag_protections`) on every repo Ferro protects, allowing only the Operator, kept converged like branch protection (ticket 71: change only when it differs).

**Blocked by:** 11 (Config Mirror)

**Status:** ready-for-agent

- [ ] Every protected repo, the Config Mirror included, has a tag protection rule for `*` allowing only the Operator
- [ ] A VM test: an Agent's tag push and tag deletion are refused; the Operator's succeeds
- [ ] The rule isn't rewritten when it already matches (no change on restart)
- [ ] Fix the `runs` check flake seen in ticket 96: `gt schema | grep -q ...` exits 141 (SIGPIPE: `grep -q` closes the pipe early under `pipefail`); capture the output first or drop `-q` (found reviewing ticket 96)
