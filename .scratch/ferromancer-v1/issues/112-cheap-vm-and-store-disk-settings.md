# 112: Cheap VM and store disk settings

**What to build:** Two settings that cost nothing in test coverage. (1) The VM checks' `ferro` node runs Gitea, Postgres, the backend and the Runs on the test driver's default of one vCPU; with four, the same checks ran 8–14 % faster (measured below). (2) The `runner`, `dev-vm` and `dev-vm-example` checks each build a microVM store disk with microvm.nix's default `mkfs.erofs` flags (`-zlz4hc -Eztailpacking -Efragments`): about 85 s each, mostly on one core, and all three again after every change to the package. In the full suite they hold three build slots while they compress, which is why `web` and `webhook` started about 100 s after the other VM checks. Give the `ferro` node more vCPUs, and give the dev VM (and the `runner` check's host) store disk flags that build fast; the dev VM is for development, so `nix run .#dev-vm` after a change gets faster for the Operator too. Found benchmarking the test loop (tickets 110–120).

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The `ferro` node of every VM check in `nix/boot-test.nix` has 4 vCPUs (`virtualisation.cores`); the `outside` and `fakehost` nodes keep the default
- [ ] The dev VM's guest (`nix/dev-vm-host.nix`, so `.#dev-vm` and `.#dev-vm-example`) and the `runner` check's host use store disk flags chosen by measurement: try no compression and fast `lz4` (`microvm.storeDiskErofsFlags`), record each one's build time and image size, and take the fastest whose image is still a reasonable size; the production default in the host module is unchanged
- [ ] `nix run .#e2e-host` passes (the dev VM still boots from the new store disk)
- [ ] The full `nix flake check` after a one-line `.rs` change is run before and after and both wall times are reported (baseline 694 s); four vCPUs per node must not make the full suite slower on this 16-core machine; if it does, use 2 and report both
- [ ] `nix flake check` passes

## Notes

- A/B 2026-11-22, at `74f8fca`, `boot`, `review` and `nix` built together (three VMs at once, the package already built), `--rebuild` to force the run:
  - 1 vCPU: `boot` 180 s, `review` 244 s, `nix` 344 s (test script times); Gitea up 26–28 s after the start.
  - 4 vCPUs (`virtualisation.cores = 4;` on the `ferro` node, next to its `memorySize`): `boot` 157 s, `review` 209 s, `nix` 317 s; Gitea up 18–20 s. The `nix` check gains least: its `devenv` evaluation is single-threaded (135 s → 137 s).
- erofs: the latest `microvm-store-disk.erofs` build log ends `60.01user 9.06system 1:25.39elapsed 80%CPU`. The full suite's timeline (build log birth and modification times): the three disk images from 126 s to 222 s, `web` started at 237 s and `webhook` at 222 s, while the other VM checks started at 132–135 s (`max-jobs = 16`).
- How to measure one check: `time nix build --rebuild --no-link -L .#checks.x86_64-linux.<name>` (the driver prints `(finished: run the VM test script, in N seconds)`). The full suite: in a scratch `git worktree`, append a comment to `src/main.rs`, then `time nix flake check -L --keep-going`.
