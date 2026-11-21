# 106: gitea-cli source fetch is refused

**What to build:** Ticket 66's run found gitea.com answering 403 for the `/archive/` URL that `fetchFromGitea` in `nix/gitea-cli.nix` uses, so on a machine without the source already in its store the build fails. The run worked around it by adding the same source to the local store from Gitea's API archive (same hash), which hides the problem here only. Found reviewing ticket 66.

**Blocked by:** 89 (Package gt and log Runs in)

**Status:** done

- [x] `nix/gitea-cli.nix` fetches from a URL that works without a warm store (e.g. `fetchurl` of the API archive `/api/v1/repos/<owner>/<repo>/archive/<rev>.tar.gz`, or a mirror), with the same hash
- [x] A build with `--option substituters ''` and the source deleted from the store (in a throwaway store via `--store`, not by deleting from the real one) succeeds

## Notes

- `src` is now `fetchzip` of Gitea's API archive, `https://gitea.com/api/v1/repos/gitea/cli/archive/v2.0.0.tar.gz`, with the hash unchanged (`sha256-htPrx0siz8G6Gt0wkoa9ACDSs+lQVWV731uzZtU43sw=`). Nothing else in the package moved: `fetchzip` hashes the unpacked tree (NAR, stripRoot) exactly as `fetchFromGitea` did, so `vendorHash` and the built `gt` are untouched.
- Same source, proven three ways: `nix store prefetch-file --unpack <api url>` returns exactly the pinned SRI hash; the old `fetchFromGitea` derivation (`https://gitea.com/gitea/cli/archive/v2.0.0.tar.gz`) and the new one declare the identical `outputHash` with method `nar`; and the tarball's tree is `cli/` → stripped to the same `source` root, `go.mod` = `module gitea.dev/cli`.
- Cold fetch, no real store touched: the new source derivation was realized in a throwaway store (`--store "local?root=$(mktemp -d)"`, its input closure copied in, `--substituters ''`), and it downloaded the API archive and produced `…-source` with the pinned hash. Temp store removed.
- The plain `/archive/` URL answers 200 from this network today, so the 403 ticket 66 hit has cleared, but the API endpoint is the one documented to serve archives to anonymous clients and is what the fix pins.
- Checks: `nix flake check --no-build`, `.#checks.x86_64-linux.{pi-bundle,skills-gt,runs}` and the `gitea-cli` package (`gt version 2.0.0`) all pass. No `src/` change, so no cargo test.
