# 75: Workspace users get fixed uids

**What to build:** The Workspace pool users get fixed, declared uids, so the guest's nftables ruleset can name them by number and the build-time ruleset check comes back. Ticket 73 set `networking.nftables.checkRuleset = false` because the build sandbox can't resolve pool user names in `meta skuid`, so a broken ruleset would only show up at boot, leaving the guest without a firewall or failing the unit. Also: `/api/runs` filters that match few Runs scan the primary key backwards, which is fine for thousands of Runs but not millions. Found reviewing tickets 73 and 39.

**Blocked by:** 73 (Runs cannot reach the host or the guest from inside)

**Status:** ready-for-agent

- [ ] Pool users have fixed uids in a declared range that can't collide with other system users, and the rule uses the numbers
- [ ] `networking.nftables.checkRuleset` is back on (the default) and `nix flake check` passes
- [ ] `runs` has indexes that serve the Run list's agent, state, repo and trigger filters in id order, or the query plan shows an index scan with 100k synthetic rows for each filter
- [ ] The boot VM test's Run reachability assertions still pass
- [ ] The sweep no longer reads the whole `runs` table every few seconds (`scheduler::past_runs`, added by ticket 26 with a `ponytail:` note): it reads only what the evaluator needs, e.g. the last non-interrupted Run per (agent, repo, item) and Rework counts per open pull request, aggregated in SQL over an index, and a test shows the evaluator gets the same rows as before (found reviewing ticket 26)
