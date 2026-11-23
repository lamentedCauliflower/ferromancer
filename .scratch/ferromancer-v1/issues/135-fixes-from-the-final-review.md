# 135: Fixes from the final review

**What to build:** The review of tickets 119, 120 and 134 found:
- two tests that pass without testing their change
- a probe that can hide a regression
- a race left in a wait
- two coverage losses (ticket 103's root build, 119's whole-module assertions)
- wrong claims in the README

Fix them. Found reviewing tickets 119, 120 and 134.

**Blocked by:** 119 (Fewer NixOS evaluations in the flake checks), 120 (Testing tiers and the final benchmark), 134 (Fixes from the fourth review)

**Status:** done

- [x] **The loop test covers the bug.** The protection failure in the loop test (`src/testgitea.rs`, about :1212–1223) comes after `l` has already passed (`Ok` at :1191 and :1198). So the block passes on the code before 134, where `passed` was already true by then.
  - Use a fresh `Loop` whose first pass fails protection, then show a wake-up still sweeps.
  - Show it fails on `ba07ca0`'s gate: put `passed` back in a scratch worktree, see the test fail, then remove the worktree.
  - Fix the test's name, its doc ("before any pass has gone through") and the comment "which that pass's provisioning set".
- [x] **The GC proves something again.** Since ticket 118, the line `ferro.fail(f"nix-store --check-validity {out}")` in `nix/boot-test/nix.py` repeats the `rooted` check above it: the sample is deterministic, so `out == rooted`. Root's `nix build` also finds the Run's path already valid and builds nothing, so ticket 103's "root writes the database" is never exercised. And the GC now runs after the restart, where a GC root left on tmpfs is already gone.
  - The Run's build and root's build are different derivations, e.g. a different name or argument, so they are different store paths and root really builds.
  - The GC and the `out` check run where they did at `094619d` (`git show 094619d:nix/boot-test/nix.py`): with the guest still up, before the restart.
- [x] **The probe cannot hide a regression.** `pushes_handled` pushes `probe.txt` to the mirror's `main`. In `a_half_committed_config_mirror_is_repaired`, the repair pass then deletes it, and that commit alone clears `is_empty`. So a `mirror` that skipped the unreadable `AGENTS.md` instead of updating it would still pass.
  - Push the probe to a side branch, since the mirror reads only `main`. Or assert that the repair commit touched `AGENTS.md`.
  - Correct the Notes line "nothing else reads the mirror's file list".
- [x] **The wait sees the probe's handler, not another one.** Its first wait accepts any `PushUpdates: ferro/config`, which may be the earlier commit's handler still running. The probe's queued handler could then start after the second wait has seen none. That is ticket 133's race in a narrower window.
  - Before taking the lock, wait until no `PushUpdates: ferro/config` is running, so the handler seen under the lock is the probe's.
  - Rename `push_handler` to `push_handler_running`.
- [x] **One Gitea CLI.** `op_token` (`src/testgitea.rs`, about :1556) copies the `gitea_cli` closure in `TempGitea::start`: the env, `-c app.ini`, and `generate-access-token --raw`. It also rebuilds `TempGitea`'s directory layout. Add one `TempGitea::cli(&self, args)` and have both call it.
- [x] **A valid host's whole `config.assertions` is still evaluated somewhere.**
  - Before 119, `failures {} == ""` and the example-config case covered every module's assertions, microvm.nix's and NixOS's included. Now they cover only `services.ferromancer.assertions`, and no check builds a host's toplevel.
  - Restore one check that forces a valid host's full `config.assertions`, for the default host and the example config. Report the eval cost it adds (`nix flake check --no-build`, second of two runs).
  - Either make `lib.devVm` force `devHost`'s assertions too, or fix README's claim (about README.md:75) that a dev VM enforces them.
- [x] **The README says what is true.** In `README.md`'s Testing section:
  - A failed suite is one with a line *starting* with `error:`. A passing `-L` log has Gitea's and the VMs' own `error:` lines.
  - `nix build --rebuild` of `cargo-test` always exits 1 (its output tarball is not reproducible), so say how to rerun that check.
  - The cargo rows were warm second runs, not after a `.rs` change: say so.
  - The 9.6 s "before" was all of `cargo test`, not the unit tier: say so.
- [x] **Notes that are wrong.**
  - Ticket 120's Notes say "No row is worse". The eval-only row (25.5–25.8 s) is over ticket 119's 25 s target: say by how much.
  - `chat-questions.py`'s comment says stop and wipe get "the 10 s of room". The bounds are 35–55 s, so it is 20 s.
- [x] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass, and so do the `nix`, `boot` and `chat-questions` VM checks, plus `agent-assertions`, `vm-options` and `dev-vm-secret-paths`

## Notes

- From the spec and standards reviews of `ba07ca0..b30648d` (2026-11-23). The full suite at `b30648d` plus a comment line passed: 12 VM checks, 429 s, no `error:` line.
- Left as judgement calls, not this ticket:
  - `head_recorded`'s parameters with one caller (134 allowed either form).
  - `.config.microvm.vms.ferro.config.config` chains in `flake.nix`.
  - `run, finished = nix_run, nix_finished` aliases.
  - `tfile` / `branch_json` names.
  - The 60 s client timeout bounds the probe POST if Gitea writes the locked row during it: a panic after 60 s, not a hang.

- **Committed, not marked done**: the two criteria left unticked are the `nix` check (the GC) and the checks of the last line. Free space on `/` fell
  from 47 GB to 20 GB during this pass, below the 25 GB stop line, so no VM check was built and nothing was collected or deleted. Everything those two
  need is in place and green at the eval and `cargo test` level; they want one `nix build --max-jobs 6 --no-link .#checks.x86_64-linux.{nix,boot,chat-questions,cargo-test,agent-assertions,vm-options,dev-vm-secret-paths}`.

### Implemented

- **The loop test** now makes its protection failure on a *fresh* `Loop`, so that pass is the loop's first: the Operator's token keeps every scope
  provisioning's first pass and the sweep need (`read:admin,write:admin,read:issue,write:issue,read:organization,read:repository,write:repository,read:user`)
  but `write:organization`, so the org's one hook cannot be deleted, which is the first thing protection does. In a scratch worktree with `ba07ca0`'s gate
  (`passed` instead of `provisioned`) the test fails: `sweep: woken early before provisioning has gone through: nothing swept`, then its 30 s wait times
  out. Renamed `the_loop_sweeps_on_a_wake_up_only_once_provisioned_and_never_on_the_way_round`; its doc and the gate's comment say what is true (provisioning,
  not a pass that went through).
- **`nix.py`**: `nixSample`'s `default.nix` takes `{ name ? "ferro-sample" }`, and root builds `--argstr name ferro-sample-root`, a derivation of its own
  (`52si46…-ferro-sample-root` against the Run's `simxvg…-ferro-sample` for that file), so root really builds and writes its own database; the script asserts
  `rooted != out`. The GC and the `out` check are back where `094619d` had them: with the guest up, before the restart, on `out`.
- **The probe** goes on a `probe` branch (`new_branch` off `main`), which the mirror (reading only `main`) leaves alone, so the repair pass's own commit is
  what clears `is_empty`. Measured, in a worktree whose `mirror` skips a file whose raw read is not 200: `a_half_committed_config_mirror_is_repaired` fails
  with "the mirror converges: left 404, right 200".
- **The wait's race was real, and wider than the ticket says.** With only the new pre-wait in, a run of that same test had the probe's handler start after
  the wait had seen none; its `is_empty` write landed in the repair pass, whose mirror then read `main` as 200 and skipped its own commit (and the break test
  passed). Nothing in Gitea's process list shows a handler that is queued but not yet started, so `pushes_handled` now ends on
  `POST /api/internal/manager/flush-queues` (`Timeout` 60 s in nanoseconds, which answers once every item queued before it has run; a queue that does not
  drain answers 408 and fails the test), then on the list naming no handler. `push_handler` is `push_handler_running`.
- **One Gitea CLI**: `TempGitea::cli(&self, args)` (this Gitea's `app.ini`, work dir, custom dir, HOME), used by `start` and by `op_token`.
- **A valid host's `config.assertions`**: a new `assertions` check in `flake.nix` reads `host.config.assertions` and
  `(devHost ./nix/dev-vm-example.nix).config.assertions` — every module's, microvm.nix's and NixOS's included. Two break tests in a worktree fail it:
  `cfg.vm.memory != 8192` → "the default host has a failing assertion: …qemu hangs…", and `reportsTo = "ghost"` in the example →
  "the dev host of the example config has a failing assertion: …there is no Agent named `ghost`". `lib.devVm` now forces its host's assertions too, so
  README's claim (line 75) is true: a store path as a secret key fails the eval ("the dev VM's host config has a failing assertion: … must be inside
  services.ferromancer.secretsDir (/secrets)").
- **README's Testing section**: the two cargo rows are warm second runs (the Nix rows are after the one-line `src/main.rs` change), the 9.6 s "before" was
  the whole `cargo test` (there was no scenario tier), a failed suite is a line *starting* with `error:` (a passing `-L` log has Gitea's and the VMs' own),
  and `--rebuild` of `cargo-test` always exits 1 at its output tarball after the tests ran green, with both ways to rerun it given.
- **Notes**: ticket 120's "No row is worse" now names the eval-only row (0.5–0.8 s over 119's 25 s target); `chat-questions.py`'s room is 20 s (the bounds
  are 35–55 s); ticket 134's `probe.txt` line says what the probe does now.

### Measured

- `devenv shell -- cargo test`: **48.6 s** wall, 70 + 2 + 6 = 78 tests green (bin suite 48.03 s). The loop test 3.8 s; the mirror test 3.2–3.8 s (2.9–3.3 s
  before, the queue flush is the difference).
- `nix flake check --no-build`: **28.38 s**, then **27.87 s** (the second, counted). Ticket 120 left it at 25.46 s, so the added evaluation costs about
  **2.4 s**: the two hosts' whole assertion lists (the new check's own `nix eval --raw .drvPath` is 4.4 s, nixpkgs included). Checks 31 → 32.
- Free space on `/`: 47 GB at the start, **20 GB** at the end.
- Pi stopped at the 25 GB disk floor before the checks. Once the Operator had freed space, the reviewer ran them as one full `nix flake check -L --keep-going` on `main` at `265815c` (135 plus the `pi_rpc` temp-file fix). It passed: every check green, including `cargo-test` and the new `assertions`; 12 VM checks; no `error:` line; 596 s wall, with the machine at a load of 7–15 from other work (`nix-devenv` 347 s, `runs` 326 s, `nix` 161 s). In `nix`, root built `ferro-sample-root`, a path of its own (`rooted != out` held), and the GC with the guest up collected the Run's `out`. Free space went from 133 GB to 125 GB.
