# 120: Testing tiers and the final benchmark

**What to build:** Tickets 110–119 and 121–125 make each loop faster, and move the logic checks out of VMs; this one measures the result the same way the baseline was measured and writes down which loop to use when, so the next person (or Agent) working on this repo runs the cheap loop first and the full suite last. Add a short "Testing" section to the README: the tiers, the command for each, what each catches, and what each costs on a 16-core machine, before and after.

**Blocked by:** 134 (Fixes from the fourth review), 131 (Main loop fixes from the third review), 132 (Coverage gaps from the third review), 133 (Harness flakes from the third review), 130 (Harness tests skip the review settle wait), 110 (Throwaway Postgres skips disk sync), 111 (Rust dependencies cached between Nix builds), 112 (Cheap VM and store disk settings), 113 (Checks read only whole lines of a live Run's file), 114 (Sweep on request for the checks), 117 (Configurable abort grace), 118 (Split the nix check), 119 (Fewer NixOS evaluations in the flake checks), 121 (Gitea starts fast in the VM checks), 125 (Port the caps and flow checks to the harness)

**Status:** ready-for-agent

- [ ] The benchmark below is re-run on `main` with all of 110–125 in, the same way, and every row has its new number in this ticket's notes
- [ ] The full suite passes twice in a row with no failure (no flake)
- [ ] The README has a "Testing" section: `devenv shell -- cargo test` (seconds; it now includes the scenario tests against a real Gitea, ticket 122, and how to run just those), one VM check `nix build .#checks.x86_64-linux.<name>` and `--rebuild` to run it again (where the checks and what each covers are listed: `nix/boot-test.nix`), and the full `nix flake check` (minutes); with the measured times, and a line saying to run the tier that covers the change first
- [ ] If any row is worse than its ticket promised, say by how much and why in the notes; do not re-tune here

## Notes

Baseline, 2026-11-22, 16 cores / 31 GB, `main` at `74f8fca`, Nix 2.35.6, devenv 2.4.0. "After a `.rs` change" means in a scratch `git worktree` of `main`, one comment line appended to `src/main.rs` (a new package, so every VM check runs).

| Loop | How | Baseline |
|---|---|---|
| Unit tests | `devenv shell -- cargo test -q`, second run | 9.6 s |
| Package after a `.rs` change | `time nix build .#default --no-link` | 66 s |
| Eval only | `time nix flake check --no-build` | 40 s |
| One VM check after a `.rs` change | package + `nix build .#checks.x86_64-linux.boot` | ~276 s (5 eval + 66 package + ~25 VM closures + 146–180 test) |
| Full suite after a `.rs` change | `time nix flake check -L --keep-going` | 694 s, with one flaky failure (`chat`, ticket 113) |

The full suite's critical path at baseline: 52 s of evaluation, the 53 s package build, 28 s of VM closures, then `nix` (557 s). Test script times of each VM check in that run (all at once, 1 vCPU each): `deprovision` 183, `recovery` 248, `workspaces` 254, `flow` 295, `chat-questions` 301, `caps` 307, `webhook` 218 (started 90 s late), `boot` 302, `web` 290 (started 105 s late), `review` 411, `rework-cap` 419, `runs` 447, `sweep` 460, `nix` 557, `containers` 343; `chat` failed. Alone they take roughly half as long.

Per-check durations can be read back from Nix's build logs: a log file under `/nix/var/log/nix/drvs/` is created when its build starts and last written when it ends (`stat -c '%W %Y'`), and each VM check's log (`bzcat`) has the driver's `(finished: ..., in N seconds)` lines for every step.

- Re-planned 2026-11-22: tickets 115 (remaining sweep sleeps) and 116 (lean fake Pi) were dropped. Most of their checks moved to the harness (122–125). If the VM checks that are left still spend long on fake Pi Runs, file that from this benchmark.
- The unit tests alone (without the harness's scenario tests) need their own command in the README, e.g. `cargo test -- --skip testgitea::`: after ticket 125, warm `cargo test` was about 55 s, nearly all of it scenario tests (ticket 130 cuts that).
