# 133: Harness flakes from the third review

**What to build:** Three harness tests have failed once each under load or in a cold sandbox:
- `a_half_committed_config_mirror_is_repaired`
- `the_rework_cap_*` (both)
- `a_cancelled_run_ends_cancelled_and_leaves_no_processes` (fixed once in ticket 130, but the review found the same kind of race in `held()`)

Each flake costs a re-run of `cargo-test` or of the full suite. The review found a cause for each. Fix them at the cause, not with longer timeouts alone. Found reviewing tickets 113, 114 and 128–130.

**Blocked by:** 131 (Main loop fixes from the third review)

**Status:** done

- [x] **Rework cap.**
  - The cause: `rework_due` compares whole seconds (`submitted_at > floor(started)`, `src/runnable.rs` around 120). With the `SETTLE` skew, a review can land in the same second as its Rework's start, and then the next Rework never becomes due and the test stalls. In production the 5 s settle always separates them.
  - The fix: the Rework-cap tests make sure each review lands after its Rework's whole second (e.g. `past_the_mark`, or skewing only the settle check). They also wait for Gitea to have recorded the pushed head before the review, as the real clock gave them time to.
  - Do not change `rework_due` for this.
- [x] **Half-committed mirror.**
  - The cause: the test tampers once Gitea's push update has landed. But the branch row plus `is_empty` need not be Gitea's last write after a push, so a later write can still undo the tamper, and 5 s is short in a cold sandbox.
  - The fix: tamper only once Gitea has finished with the repo (wait for its queue to drain, or for every write the push makes), then assert the tampered state right before the pass. Give the wait a generous bound.
- [x] **`held()`.** It reads `pid-<id>` as soon as the row says `running`, but the supervisor sets `running` after a pipe write, which can come before `fake-ferro-run.sh`'s `echo $! >`. Read the pid file inside the wait, retrying a missing or empty file.
- [x] **`until!`.** It checks its deadline only after an `Err`, so a check that blocks (a pass stuck on Gitea) is never cut off. Bound each attempt too (e.g. `tokio::time::timeout`). `passes_until_listed` does not run its extra passes after the deadline.
- [x] **Shown stable.** Each of the three tests passes 20 times in a row alone, and 10 times while the whole `cargo test` runs beside it in a loop (or under a CPU load such as `stress-ng --cpu 16`, or a `nix build` of three VM checks). Report the counts.
- [x] `devenv shell -- cargo test` (twice; report the warm wall time) and `nix build .#checks.x86_64-linux.cargo-test` pass

## Notes

- From the standards review of `ebcd66a..a427059` (2026-11-23). Line numbers are at `a427059`.
- History: the mirror test failed once in a cold `cargo-test` sandbox (ticket 130's notes). Both Rework-cap tests failed once in `cargo-test` under host load (ticket 114's run). The cancel test failed once under load and was fixed in 130 by waiting for the hold in the Run's group.

## What the change took

- **Rework cap** (`the_rework_cap` passes through a new `cap_passes`): before each pass it waits for two things the production clock's 5 s settle gave for free.
  `head_recorded` polls `pulls/2`'s `head.sha` against `branches/feat`'s `commit.id`: Gitea updates the branch at the push and the pull request through its own
  queued task, so a review submitted in between is read against the head before the Rework's. And the newest Rework Run must have started more than a second
  ago (`started_at > now() - interval '1 second'` counts none), so the review the next pass starts is stamped in a later whole second than that Rework's
  `started_at`: the comparison `runnable::rework_due` makes. `rework_due` is untouched. Measured: the second wait engages three times per test run (once per
  round) at 730 / 748 / 749 ms, so ~2.2 s of each cap test is the gate, and it is what used to be the flake. (The first version of the gate used
  `started_at >= date_trunc('second', now())` and never waited at all; instrumenting the wait is how that showed up.) `cap` alone 9.5 s, `capo` 9.1 s
  (ticket 130: ~8.5 s each).
- **Half-committed mirror** (`pushes_handled`): Gitea's push update is a queued handler (`services/repository/push.go`, `push_update`), not the commit's
  request: it writes the repo's size, then for a new branch `is_empty`/`default_branch`, then the repo's own `updated_unix`, so the branch row and
  `is_empty = false` can both be in place while a later write of its own is still to come — and the tamper set `is_empty = true`, which that write undoes.
  Nothing in the database orders those, so the test waits for the handler itself: its first write (the size; nothing else sets a repo's size) is in, and it
  is gone from Gitea's process list, which it is in for its whole run. The list is a new `internal()` helper: `GET /api/internal/manager/processes` on
  Gitea's loopback listener with the `INTERNAL_TOKEN` header (the manager CLI reaches it through `ROOT_URL`, `http://localhost/gitea`, which nothing
  listens on here). Bounds are 60 s each. The tampered state is then asserted right before the pass: empty, `raw` 404, and no branch row of Gitea's left.
- **`held()`**: the pid file is read inside an `until!`, retrying a missing or empty one (`pid-<id>`), instead of `.expect` right after the row says
  `running`.
- **`until!`**: each attempt is `tokio::time::timeout` on what is left of the deadline, so a pass stuck on a Gitea call fails the wait instead of outliving
  it; `passes_until_listed`'s `more` passes moved out of the wait, so they only start once the comment was found, before the deadline.
- Touched no `nix/` file and no VM check script, so no VM check was run; `nix flake check` is left to the reviewer's full-suite run.

## Numbers

- **20/20 alone** for each: `a_half_committed_config_mirror_is_repaired`, `the_rework_cap_for_an_implementers_pull_request`,
  `the_rework_cap_for_an_owners_pull_request`, `a_cancelled_run_ends_cancelled_and_leaves_no_processes` (80/80).
- **10/10 under load** for each (40/40), while `cargo test` ran beside it in a loop: load average 8–21, the cap tests 9–18 s each.
- Warm `devenv shell -- cargo test`: **47 s / 47 s** (bin suite 46.33 / 46.10 s), **78 tests** (70 bin, 2 `fake-pi`, 6 `pi_rpc`), all green — ticket 131
  measured 48.6 s for the same suite.
- `nix build -L --no-link .#checks.x86_64-linux.cargo-test`: passed, **checkPhase 1 m 9 s**, 78 tests green; the first, cold sandbox run is where the
  mirror test flaked before.
