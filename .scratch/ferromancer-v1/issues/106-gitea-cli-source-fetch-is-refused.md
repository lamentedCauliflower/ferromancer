# 106: gitea-cli source fetch is refused

**What to build:** Ticket 66's run found gitea.com answering 403 for the `/archive/` URL that `fetchFromGitea` in `nix/gitea-cli.nix` uses, so on a machine without the source already in its store the build fails. The run worked around it by adding the same source to the local store from Gitea's API archive (same hash), which hides the problem here only. Found reviewing ticket 66.

**Blocked by:** 89 (Package gt and log Runs in)

**Status:** ready-for-agent

- [ ] `nix/gitea-cli.nix` fetches from a URL that works without a warm store (e.g. `fetchurl` of the API archive `/api/v1/repos/<owner>/<repo>/archive/<rev>.tar.gz`, or a mirror), with the same hash
- [ ] A build with `--option substituters ''` and the source deleted from the store (in a throwaway store via `--store`, not by deleting from the real one) succeeds
