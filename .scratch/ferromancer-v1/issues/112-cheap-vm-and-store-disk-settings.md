# 112: Cheap VM and store disk settings

**What to build:** Two settings that cost nothing in test coverage. (1) The VM checks' `ferro` node runs Gitea, Postgres, the backend and the Runs on the test driver's default of one vCPU; with four, the same checks ran 8–14 % faster (measured below). (2) The `runner`, `dev-vm` and `dev-vm-example` checks each build a microVM store disk with microvm.nix's default `mkfs.erofs` flags (`-zlz4hc -Eztailpacking -Efragments`): about 85 s each, mostly on one core, and all three again after every change to the package. In the full suite they hold three build slots while they compress, which is why `web` and `webhook` started about 100 s after the other VM checks. Give the `ferro` node more vCPUs, and give the dev VM (and the `runner` check's host) store disk flags that build fast; the dev VM is for development, so `nix run .#dev-vm` after a change gets faster for the Operator too. Found benchmarking the test loop (tickets 110–120).

**Blocked by:** None (can start immediately)

**Status:** done

- [ ] The `ferro` node of every VM check in `nix/boot-test.nix` has 4 vCPUs (`virtualisation.cores`); the `outside` and `fakehost` nodes keep the default
- [x] The dev VM's guest (`nix/dev-vm-host.nix`, so `.#dev-vm` and `.#dev-vm-example`) and the `runner` check's host use store disk flags chosen by measurement: try no compression and fast `lz4` (`microvm.storeDiskErofsFlags`), record each one's build time and image size, and take the fastest whose image is still a reasonable size; the production default in the host module is unchanged
- [x] `nix run .#e2e-host` passes (the dev VM still boots from the new store disk)
- [x] The full `nix flake check` after a one-line `.rs` change is run before and after and both wall times are reported (baseline 694 s); four vCPUs per node must not make the full suite slower on this 16-core machine; if it does, use 2 and report both
- [x] `nix flake check` passes

## Notes

- A/B 2026-11-22, at `74f8fca`, `boot`, `review` and `nix` built together (three VMs at once, the package already built), `--rebuild` to force the run:
  - 1 vCPU: `boot` 180 s, `review` 244 s, `nix` 344 s (test script times); Gitea up 26–28 s after the start.
  - 4 vCPUs (`virtualisation.cores = 4;` on the `ferro` node, next to its `memorySize`): `boot` 157 s, `review` 209 s, `nix` 317 s; Gitea up 18–20 s. The `nix` check gains least: its `devenv` evaluation is single-threaded (135 s → 137 s).
- erofs: the latest `microvm-store-disk.erofs` build log ends `60.01user 9.06system 1:25.39elapsed 80%CPU`. The full suite's timeline (build log birth and modification times): the three disk images from 126 s to 222 s, `web` started at 237 s and `webhook` at 222 s, while the other VM checks started at 132–135 s (`max-jobs = 16`).
- How to measure one check: `time nix build --rebuild --no-link -L .#checks.x86_64-linux.<name>` (the driver prints `(finished: run the VM test script, in N seconds)`). The full suite: in a scratch `git worktree`, append a comment to `src/main.rs`, then `time nix flake check -L --keep-going`.
- Ticket 112, 2026-11-22, at `0ea48fb` (110 and 111 in), same machine (16 cores), full suite in a scratch worktree with a comment appended to `src/main.rs`, `time nix flake check -L --keep-going`:
  - before, one vCPU per node: **564 s** (9m24), all checks pass.
  - after, `virtualisation.cores = 4;`: **635 s** (10m35) — 15 % slower, not faster: with 15 checks in parallel, 60 vCPU threads on 16 cores oversubscribe, and every check's own test script got longer (`nix` 472 s → 540 s). It also turned up a flake: `sweep` failed at "must fail: journalctl … reading ferro/nopr failed" — a sweep already in flight when `paused()` SIGSTOPs the backend read `nopr` from the org listing before `has_pull_requests=false` landed, then 404s on its pull requests.
  - after, `virtualisation.cores = 2;`: **534 s** (8m55), all checks pass. Per the third criterion's fallback, the node keeps 2 (the first criterion's 4 is left unticked: it measured slower; use 4 again on a machine with more cores).
  - The after runs had the crate's build cached, so the full-suite totals are only comparable within ~100 s; the test phase alone, `nix build --rebuild` over the 16 VM checks with the package built: **495 s at 1 vCPU and 495 s at 2 vCPU** (8m15 each) — two is free, not faster. Isolated three-at-a-time gains (the A/B above) do not survive the suite's concurrency.
- erofs, `nix/dev-vm-host.nix`'s guest closure, `microvm-store-disk.erofs` cold, then `stat -c %s`:
  - default (`-zlz4hc -Eztailpacking -Efragments`): 34 s, 1.08 GiB (1127976960 B).
  - `-zlz4 -Eztailpacking -Efragments`: 14 s, 1.15 GiB.
  - `-zlz4`: 7 s, 1.26 GiB (1356673024 B) — taken: 5× faster for 17 % more image.
  - none: 7 s, 2.09 GiB — no faster than lz4, so not worth the size.
  - The `runner` check's host: default 16 s / 1.08 GiB, `-zlz4` 7 s / 1.26 GiB (warm caches; the same flags there). `dev-vm-example`'s disk built in 11.5 s under `nix build`. The production default in `nix/host.nix` is untouched.
