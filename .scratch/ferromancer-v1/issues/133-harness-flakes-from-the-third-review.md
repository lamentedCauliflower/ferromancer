# 133: Harness flakes from the third review

**What to build:** Three harness tests have failed once each under load or in a cold sandbox:
- `a_half_committed_config_mirror_is_repaired`
- `the_rework_cap_*` (both)
- `a_cancelled_run_ends_cancelled_and_leaves_no_processes` (fixed once in ticket 130, but the review found the same kind of race in `held()`)

Each flake costs a re-run of `cargo-test` or of the full suite. The review found a cause for each. Fix them at the cause, not with longer timeouts alone. Found reviewing tickets 113, 114 and 128–130.

**Blocked by:** 131 (Main loop fixes from the third review)

**Status:** ready-for-agent

- [ ] **Rework cap.**
  - The cause: `rework_due` compares whole seconds (`submitted_at > floor(started)`, `src/runnable.rs` around 120). With the `SETTLE` skew, a review can land in the same second as its Rework's start, and then the next Rework never becomes due and the test stalls. In production the 5 s settle always separates them.
  - The fix: the Rework-cap tests make sure each review lands after its Rework's whole second (e.g. `past_the_mark`, or skewing only the settle check). They also wait for Gitea to have recorded the pushed head before the review, as the real clock gave them time to.
  - Do not change `rework_due` for this.
- [ ] **Half-committed mirror.**
  - The cause: the test tampers once Gitea's push update has landed. But the branch row plus `is_empty` need not be Gitea's last write after a push, so a later write can still undo the tamper, and 5 s is short in a cold sandbox.
  - The fix: tamper only once Gitea has finished with the repo (wait for its queue to drain, or for every write the push makes), then assert the tampered state right before the pass. Give the wait a generous bound.
- [ ] **`held()`.** It reads `pid-<id>` as soon as the row says `running`, but the supervisor sets `running` after a pipe write, which can come before `fake-ferro-run.sh`'s `echo $! >`. Read the pid file inside the wait, retrying a missing or empty file.
- [ ] **`until!`.** It checks its deadline only after an `Err`, so a check that blocks (a pass stuck on Gitea) is never cut off. Bound each attempt too (e.g. `tokio::time::timeout`). `passes_until_listed` does not run its extra passes after the deadline.
- [ ] **Shown stable.** Each of the three tests passes 20 times in a row alone, and 10 times while the whole `cargo test` runs beside it in a loop (or under a CPU load such as `stress-ng --cpu 16`, or a `nix build` of three VM checks). Report the counts.
- [ ] `devenv shell -- cargo test` (twice; report the warm wall time) and `nix build .#checks.x86_64-linux.cargo-test` pass

## Notes

- From the standards review of `ebcd66a..a427059` (2026-11-23). Line numbers are at `a427059`.
- History: the mirror test failed once in a cold `cargo-test` sandbox (ticket 130's notes). Both Rework-cap tests failed once in `cargo-test` under host load (ticket 114's run). The cancel test failed once under load and was fixed in 130 by waiting for the hold in the Run's group.
