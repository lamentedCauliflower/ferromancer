# 118: Split the nix check

**What to build:** `nix` is the slowest check and so the floor of the full suite: 344 s alone at 1 vCPU and 557 s in the full suite, where everything else was done long before. Most of it is `devenv` evaluating nixpkgs inside the VM, single-threaded: 135 s for the held Run (`devenv test`, `devenv shell`, then a shell kept open during the GC) and 82 s more for a second Run that runs `devenv shell` again only to show it finds the profile the first left. Split it into two checks that build in parallel, `nix` (the daemon, trust, substituters, the plain build and its reuse, fixed-output builds, root without the daemon across a restart) and `nix-devenv` (devenv and the GC). In `nix-devenv`, show the second Run's reuse without a second `devenv` evaluation: a later Run, in another Workspace, finds the first Run's profile still valid in the shared store with the same registration time.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] `nix/boot-test.nix` has `nix` and `nix-devenv`, each a fresh VM with the memory and store volume its half needs; every assertion of today's `nix` check is in exactly one of them, unweakened, except the reuse one below (list the mapping in the commit message, as ticket 82 did)
- [x] The second-Run reuse is asserted from a Run of the fake Pi (a pool user, not root) as: the profile path the first Run printed is valid in the store and its registration time is unchanged, with no `devenv` command in that Run; the check's comment says why this proves reuse (Nix builds a path only when it is not valid) and that the earlier form ran `devenv shell` again
- [x] The plain `nix build` reuse (Run 1 builds, Run 2 builds nothing, same registration time) stays as it is
- [x] Both pass, each twice with `--rebuild`; the longer of the two takes at most 240 s of test script alone (baseline: the single check, 344 s at 1 vCPU)
- [x] The comment listing the VM checks above `checks.${system}` in `flake.nix` names the new check

## Notes

- Timeline of `nix` alone, 1 vCPU, 2026-11-22: three nodes boot and Gitea is up by ~46 s; the `build` Runs (ids 1, 2) and `fod` (3) end by ~85 s; the held `devenv` Run (4) is in its shell at ~245 s (`ls /state/workspaces/pool*/home/in-shell`, 135–160 s); `systemctl start nix-gc` 14 s; the second `devenv` Run (5) succeeds 82 s later; GC 9 s; root's own `nix build`, power-off and restart ~25 s.
- The script is `nix/boot-test/nix.py` (Runs through its `run(mode, hold)` helper) and the fake Pi is `nix/boot-test/nix-pi.sh` (`build`, `fod` and `devenv` modes); a new mode for the reuse Run is the obvious shape.
- The `nix` check gains least from more vCPUs (ticket 112: 344 → 317 s), because the evaluation is single-threaded; splitting and dropping the second evaluation are what move it.
- Built: `nix` 80.6 s of test script, `nix-devenv` 153.0 s, one `nix build --max-jobs 6` of both (169 s wall). With `--rebuild` twice more: 77.8 / 149.9 s and 79.4 / 153.9 s (152 s and 156 s wall). All six runs green.
- `nix-devenv` gained one thing its half did not have: a root `nix build` of the sample before the held Run, so the GC still has a path nothing holds to collect (the old check used the first `build` Run's output, which now lives in `nix`).
- `nix-devenv` has no `net`: devenv builds from the store's own inputs, so it no longer pays for the `outside` and `fakehost` nodes. `nix` kept the node's 3 GiB of RAM down to the driver's default, which is enough without nixpkgs to evaluate.
