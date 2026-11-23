# 120: Testing tiers and the final benchmark

**What to build:** Tickets 110–119 and 121–125 make each loop faster, and move the logic checks out of VMs; this one measures the result the same way the baseline was measured and writes down which loop to use when, so the next person (or Agent) working on this repo runs the cheap loop first and the full suite last. Add a short "Testing" section to the README: the tiers, the command for each, what each catches, and what each costs on a 16-core machine, before and after.

**Blocked by:** 134 (Fixes from the fourth review), 131 (Main loop fixes from the third review), 132 (Coverage gaps from the third review), 133 (Harness flakes from the third review), 130 (Harness tests skip the review settle wait), 110 (Throwaway Postgres skips disk sync), 111 (Rust dependencies cached between Nix builds), 112 (Cheap VM and store disk settings), 113 (Checks read only whole lines of a live Run's file), 114 (Sweep on request for the checks), 117 (Configurable abort grace), 118 (Split the nix check), 119 (Fewer NixOS evaluations in the flake checks), 121 (Gitea starts fast in the VM checks), 125 (Port the caps and flow checks to the harness)

**Status:** done

- [x] The benchmark below is re-run on `main` with all of 110–125 in, the same way, and every row has its new number in this ticket's notes
- [x] The full suite passes twice in a row with no failure (no flake) *(Review 2026-11-23: the second plain run here was a cached no-op; the review's own full suite at `b30648d` plus a comment line, a fresh run of all 12 VM checks, passed in 429 s, which makes the second.)*
- [x] The README has a "Testing" section: `devenv shell -- cargo test` (seconds; it now includes the scenario tests against a real Gitea, ticket 122, and how to run just those), one VM check `nix build .#checks.x86_64-linux.<name>` and `--rebuild` to run it again (where the checks and what each covers are listed: `nix/boot-test.nix`), and the full `nix flake check` (minutes); with the measured times, and a line saying to run the tier that covers the change first
- [x] If any row is worse than its ticket promised, say by how much and why in the notes; do not re-tune here

## Notes

Baseline, 2026-11-22, 16 cores / 31 GB, `main` at `74f8fca`, Nix 2.35.6, devenv 2.4.0. "After a `.rs` change" means in a scratch `git worktree` of `main`, one comment line appended to `src/main.rs` (a new package, so every VM check runs).

| Loop | How | Baseline | After |
|---|---|---|---|
| Unit tests | `devenv shell -- cargo test -- --skip testgitea::`, second run | 9.6 s (the whole `cargo test`: there was no scenario tier) | 4.4 s |
| Scenario tests | `devenv shell -- cargo test testgitea::`, second run | — (in VMs, `sweep`/`review`/`rework-cap`/`caps`/`flow` at 200–350 s each) | 48.8 s |
| `cargo-test` check | `time nix build .#checks.x86_64-linux.cargo-test` | — (came with ticket 111) | 70 s (checkPhase 1 m 07 s) |
| Package after a `.rs` change | `time nix build .#default --no-link` | 66 s | 17.2 s |
| Eval only | `time nix flake check --no-build` | 40 s | 25.5 s |
| One VM check after a `.rs` change | package + `nix build .#checks.x86_64-linux.boot` | ~276 s (5 eval + 66 package + ~25 VM closures + 146–180 test) | 150 s (17.2 package + 133.3 `boot`, of which 121.9 test script) |
| Full suite after a `.rs` change | `time nix flake check -L --keep-going` | 694 s, with one flaky failure (`chat`, ticket 113) | 419 s (7 min), all checks passed |

The full suite's critical path at baseline: 52 s of evaluation, the 53 s package build, 28 s of VM closures, then `nix` (557 s). Test script times of each VM check in that run (all at once, 1 vCPU each): `deprovision` 183, `recovery` 248, `workspaces` 254, `flow` 295, `chat-questions` 301, `caps` 307, `webhook` 218 (started 90 s late), `boot` 302, `web` 290 (started 105 s late), `review` 411, `rework-cap` 419, `runs` 447, `sweep` 460, `nix` 557, `containers` 343; `chat` failed. Alone they take roughly half as long.

Per-check durations can be read back from Nix's build logs: a log file under `/nix/var/log/nix/drvs/` is created when its build starts and last written when it ends (`stat -c '%W %Y'`), and each VM check's log (`bzcat`) has the driver's `(finished: ..., in N seconds)` lines for every step.

- Re-planned 2026-11-22: tickets 115 (remaining sweep sleeps) and 116 (lean fake Pi) were dropped. Most of their checks moved to the harness (122–125). If the VM checks that are left still spend long on fake Pi Runs, file that from this benchmark.
- The unit tests alone (without the harness's scenario tests) need their own command in the README, e.g. `cargo test -- --skip testgitea::`: after ticket 125, warm `cargo test` was about 55 s, nearly all of it scenario tests (ticket 130 cuts that).

### Measured, 2026-11-23 (16 cores / 31 GB, `main` at `5f1b964`, Nix 2.35.6, devenv 2.4.0)

Same method as the baseline: a scratch `git worktree add --detach /tmp/ferro-bench-120 HEAD` with one comment line appended to
`src/main.rs`, removed afterwards; both cargo tiers in devenv, second run of each.

- Unit tests `cargo test -- --skip testgitea::`: **4.13 / 4.37 s** wall (48 lib + 2 fake-pi + 6 `pi_rpc`; lib suite 3.60 / 3.82 s). Baseline 9.6 s.
- Scenario tests `cargo test testgitea::`: **48.20 / 48.76 s** wall (22 tests). Baseline: the five VM checks it replaces, 200–350 s of script each.
  `cargo test` with no filter is both tiers, ~53 s.
- `cargo-test` check: **69.87 s** wall, checkPhase 1 m 07 s (70 + 2 + 6 tests), a no-op on the second invocation. In a loaded run (`--rebuild`
  beside 12 VM checks) checkPhase 2 m 21 s.
- Package after the `.rs` change: **17.18 s** (`nix build --no-link -L .#default`; the deps derivation was reused, as ticket 111 promises).
- Eval only: **25.79 / 25.46 s** (`nix flake check --no-build`).
- One VM check, `boot`, after the package: **133.34 s** wall, script 121.87 s, `waiting for unit gitea.service` 14.63 s.
- Full suite in a fresh worktree with the `.rs` change: **419.28 s** (6 m 59 s), exit 0, **all checks passed**; no `error:` line in the log
  (the `error:` lines inside it are Gitea's and the checks' own, in the VMs). Ticket 112's after was 534 s and ticket 125's 472 s.
  Script times (12 VM checks at once, 2 vCPU each): `runs` 315.5, `nix-devenv` 265.8, `web` 213.0, `boot` 205.0, `containers` 196.0,
  `chat-questions` 166.5, `nix` 141.3, `chat` 140.4, `webhook` 134.8, `workspaces` 115.9, `recovery` 98.6, `deprovision` 66.3.
  `runs` is the critical path now (ticket 125 saw it at 304 s), not `nix` (354 s there, 141 s after ticket 118 split it).

Second run, no flake: `nix flake check -L --keep-going` again in the same worktree, **30.65 s**, exit 0, `all checks passed!` (nothing was
rebuilt: that is evaluation plus the cached outputs). Because a plain second suite run cannot re-run a built check, the 12 VM checks and
`cargo-test` were then forced with `nix build --rebuild` in the same worktree: all 12 VM checks passed (scripts 96–352 s, under the load of
all 13 at once) and `cargo-test`'s tests passed (70 + 2 + 6). That command exits 1, at `cargo-test` only, with "may not be deterministic:
output … differs": `--rebuild` refuses the check's own output tarball, which is not bit-reproducible, after its tests ran green — the
derivation it cannot check, not a failed test.

No row is worse than its ticket promised, with one exception: the eval-only row (25.5–25.8 s) is 0.5–0.8 s over ticket 119's 25 s target, as that
ticket's own notes say of its 25.42 s. The two that moved least are `cargo-test` (1 m 07 s, ticket 134's 1 m 06 s: the scenario tests
are the wall, and they are the tier's point) and `runs` (315 s in the suite, ticket 125's 304 s: it is the longest check left, and this
ticket moves nothing).
