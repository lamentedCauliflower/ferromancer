# 21: Shared Nix store, substituters and devenv for Runs

**What to build:** Runs can use Nix and devenv as unprivileged users. A writable Nix store overlay on the state volume is shared by all Runs, so caches persist. Daemon-wide substituters include devenv's cache. Nix GC runs on a schedule.

**Blocked by:** 13 (Run supervisor with Workspace pool)

**Status:** ready-for-agent

- [ ] A fake-Pi Run runs `devenv shell -- <cmd>` and `devenv test` in a sample repo
- [ ] A second Run of the same repo reuses cached store paths, with no rebuild
- [ ] Pool users aren't trusted Nix users, yet the configured substituters are used
- [ ] Scheduled GC runs and doesn't break a running Run
- [ ] A VM test covers the above
- [ ] Decide whether ticket 49's `implement` skill should run `devenv init` in repos without `devenv.nix`: that puts devenv scaffolding into every pull request on such a repo. Either the skill keeps it out of commits (a local, uncommitted devenv) unless the ticket asks for it, or the spec says repos are expected to adopt devenv; update the skill to match (found reviewing ticket 49)
