# 135: Fixes from the final review

**What to build:** The review of tickets 119, 120 and 134 found:
- two tests that pass without testing their change
- a probe that can hide a regression
- a race left in a wait
- two coverage losses (ticket 103's root build, 119's whole-module assertions)
- wrong claims in the README

Fix them. Found reviewing tickets 119, 120 and 134.

**Blocked by:** 119 (Fewer NixOS evaluations in the flake checks), 120 (Testing tiers and the final benchmark), 134 (Fixes from the fourth review)

**Status:** ready-for-agent

- [ ] **The loop test covers the bug.** The protection failure in the loop test (`src/testgitea.rs`, about :1212–1223) comes after `l` has already passed (`Ok` at :1191 and :1198). So the block passes on the code before 134, where `passed` was already true by then.
  - Use a fresh `Loop` whose first pass fails protection, then show a wake-up still sweeps.
  - Show it fails on `ba07ca0`'s gate: put `passed` back in a scratch worktree, see the test fail, then remove the worktree.
  - Fix the test's name, its doc ("before any pass has gone through") and the comment "which that pass's provisioning set".
- [ ] **The GC proves something again.** Since ticket 118, the line `ferro.fail(f"nix-store --check-validity {out}")` in `nix/boot-test/nix.py` repeats the `rooted` check above it: the sample is deterministic, so `out == rooted`. Root's `nix build` also finds the Run's path already valid and builds nothing, so ticket 103's "root writes the database" is never exercised. And the GC now runs after the restart, where a GC root left on tmpfs is already gone.
  - The Run's build and root's build are different derivations, e.g. a different name or argument, so they are different store paths and root really builds.
  - The GC and the `out` check run where they did at `094619d` (`git show 094619d:nix/boot-test/nix.py`): with the guest still up, before the restart.
- [ ] **The probe cannot hide a regression.** `pushes_handled` pushes `probe.txt` to the mirror's `main`. In `a_half_committed_config_mirror_is_repaired`, the repair pass then deletes it, and that commit alone clears `is_empty`. So a `mirror` that skipped the unreadable `AGENTS.md` instead of updating it would still pass.
  - Push the probe to a side branch, since the mirror reads only `main`. Or assert that the repair commit touched `AGENTS.md`.
  - Correct the Notes line "nothing else reads the mirror's file list".
- [ ] **The wait sees the probe's handler, not another one.** Its first wait accepts any `PushUpdates: ferro/config`, which may be the earlier commit's handler still running. The probe's queued handler could then start after the second wait has seen none. That is ticket 133's race in a narrower window.
  - Before taking the lock, wait until no `PushUpdates: ferro/config` is running, so the handler seen under the lock is the probe's.
  - Rename `push_handler` to `push_handler_running`.
- [ ] **One Gitea CLI.** `op_token` (`src/testgitea.rs`, about :1556) copies the `gitea_cli` closure in `TempGitea::start`: the env, `-c app.ini`, and `generate-access-token --raw`. It also rebuilds `TempGitea`'s directory layout. Add one `TempGitea::cli(&self, args)` and have both call it.
- [ ] **A valid host's whole `config.assertions` is still evaluated somewhere.**
  - Before 119, `failures {} == ""` and the example-config case covered every module's assertions, microvm.nix's and NixOS's included. Now they cover only `services.ferromancer.assertions`, and no check builds a host's toplevel.
  - Restore one check that forces a valid host's full `config.assertions`, for the default host and the example config. Report the eval cost it adds (`nix flake check --no-build`, second of two runs).
  - Either make `lib.devVm` force `devHost`'s assertions too, or fix README's claim (about README.md:75) that a dev VM enforces them.
- [ ] **The README says what is true.** In `README.md`'s Testing section:
  - A failed suite is one with a line *starting* with `error:`. A passing `-L` log has Gitea's and the VMs' own `error:` lines.
  - `nix build --rebuild` of `cargo-test` always exits 1 (its output tarball is not reproducible), so say how to rerun that check.
  - The cargo rows were warm second runs, not after a `.rs` change: say so.
  - The 9.6 s "before" was all of `cargo test`, not the unit tier: say so.
- [ ] **Notes that are wrong.**
  - Ticket 120's Notes say "No row is worse". The eval-only row (25.5–25.8 s) is over ticket 119's 25 s target: say by how much.
  - `chat-questions.py`'s comment says stop and wipe get "the 10 s of room". The bounds are 35–55 s, so it is 20 s.
- [ ] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass, and so do the `nix`, `boot` and `chat-questions` VM checks, plus `agent-assertions`, `vm-options` and `dev-vm-secret-paths`

## Notes

- From the spec and standards reviews of `ba07ca0..b30648d` (2026-11-23). The full suite at `b30648d` plus a comment line passed: 12 VM checks, 429 s, no `error:` line.
- Left as judgement calls, not this ticket:
  - `head_recorded`'s parameters with one caller (134 allowed either form).
  - `.config.microvm.vms.ferro.config.config` chains in `flake.nix`.
  - `run, finished = nix_run, nix_finished` aliases.
  - `tfile` / `branch_json` names.
  - The 60 s client timeout bounds the probe POST if Gitea writes the locked row during it: a panic after 60 s, not a hang.
