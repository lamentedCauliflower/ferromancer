# 123: Port the sweep check to the harness

**What to build:** Ticket 122 gave the tests a real Gitea and the main loop's pass to call directly, and ported the `sweep` check's first scenario. Port the rest of `nix/boot-test/sweep.py` the same way, then delete the `sweep` VM check:

- the full pool (held Runs, no Claim for an item that cannot start, a repo created meanwhile still protected and stripped of its creator's admin, the start once a Workspace is free)
- parking behind a closing pull request, including a stacked one
- unreadable repos (`bad`, `nopr`)
- the no-progress rule, and the edits that add no event (ticket 85)
- the comment every Run leaves (ticket 29)
- the multiple-assignee Escalation

Each "N sweeps go by" sleep becomes N calls of the pass, so nothing waits on the clock. The VM check's `paused()` (SIGSTOP of the backend, so no sweep sees a half-done change) is not needed when the test calls the pass itself. That also ends the `nopr` flake ticket 112 saw (a sweep in flight across the SIGSTOP). Found benchmarking the test loop (tickets 110–125).

**Blocked by:** 122 (Sweep scenarios against a real Gitea, without a VM), 126 (Harden the Gitea test harness)

**Status:** done

- [x] Every scenario of `sweep.py` is a Rust test on the ticket 122 harness. A test may hold several scenarios that share setup, but each assertion of the Python keeps its meaning. For one that reads the backend's log (`journalctl ... 'reading ferro/bad failed'`), assert what the pass returns or does instead, or capture the message.
- [x] A Run that must be live while passes go by ("a second Run would have started during the first") is held, not timed.
- [x] Some assertions need the VM. `test ! -e /state/workspaces/{user}` (the Workspace is wiped after the Run) is one. Each of these is already covered by another VM check, or moves to one: say which, by file and line, in the notes.
- [x] `sweep` is the one check that runs Gitea's real JWT key generation (`realJwtKey = true` in its `mk` line, and the key assertion in `sweep.py`, ticket 121), so ticket 109's fix stays tested. Both move to a VM check that stays (e.g. `boot` or `recovery`) before `sweep` goes.
- [x] The `sweep` check is gone: its `mk` line in `nix/boot-test.nix` and `nix/boot-test/sweep.py`. Fix any comment that points at it, e.g. `review.py`'s and `rework-cap.py`'s headers.
- [x] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass. Report the new tests' total time (the VM check took about 350 s of test script in the full suite).
- [ ] `nix flake check` passes

## Notes

- `sweep.py`'s sections start at lines 1, 36, 54, 61, 79, 90, 115, 149 and 162 (the comment blocks).
- The pass and the sweep are separate (ADR 0004, `docs/adr/0004-sweep-is-truth-webhook-is-wakeup.md`). Some of these sleeps prove that provisioning or protection changes nothing, so they need the full pass, not just `scheduler::sweep`.
- `full_pass` returns only provisioning's error. `reading {repo} failed, skipping it this sweep` is an `eprintln` inside `scheduler::sweep` (`src/scheduler.rs`, the `Err(e) => eprintln!` in the snapshot loop). To assert which repos were skipped, have the sweep say so: return them, or record them where the test can read them. Never parse stderr. (Review of 110–122.)

## What the port took

- One Rust test per repository scenario, on the ticket 122 harness (`src/testgitea.rs`): `a_full_pool_protects_and_provisions_but_starts_no_run`,
  `a_closing_pull_request_parks_an_issue_until_it_closes` (parking and the stacked pull request), `an_unreadable_repo_is_skipped_and_the_sweep_goes_on`,
  `the_no_progress_rule_the_edits_that_add_no_event_and_the_comment_of_every_run` (the quiet rule, ticket 85's edits, ticket 29's comments, `silent`)
  and `multiple_assignees_are_escalated_once_and_never_run`; the first scenario stays as ticket 122 ported it. Every "N sweeps go by" sleep is N calls of
  `Ferro::pass`. Where the VM check froze the backend (`paused()`) the test simply makes its API calls between two passes, so the `nopr` flake ticket 112
  saw (a sweep in flight across the SIGSTOP) cannot happen.
- A Run that must be live while passes go by is held on the harness's own `hold` file (the fake Pi waits on `$HOME/../hold`): the two Runs that fill the
  pool in the full-pool scenario, and the Claim the first scenario holds. `assert!(ferro.supervisor.pool_full())` stands in for `pgrep -u pool1/pool2`.
- The skipped repos are said, not logged: `scheduler::sweep` and `snapshot` return the repos they could not read, `main::full_pass` returns that list
  (`main` drops it: the log line is still written for the Operator), and `Ferro::pass` hands it to the test. `an_unreadable_repo_is_skipped_and_the_sweep_goes_on`
  asserts `skipped == ["ferro/bad"]`, which covers both of the Python's `journalctl` assertions (the skip line for `bad`, and none for `nopr`).
- One edit assertion needs Gitea's whole-second stamps (`runnable::changed_by_others` compares them as strings): an edit made in the second the progress
  mark was stamped with sorts with it and wakes nothing. `past_the_mark` waits (at most a second) for the mark's stamp to be a second behind, instead of
  the VM's 7 s sleep; five runs of that test in a row were green.
- Assertions left to the VM, and where they live now:
  - `test ! -e /state/workspaces/{user}` (the Workspace is wiped after its Run): `nix/boot-test/runs.py:43` (also `nix/boot-test/workspaces.py:54`,
    `nix/boot-test/containers.py:25`, `nix/boot-test/nix.py:78`). The harness has no pool users or Workspace volume; the Run's own directory goes with the
    `Ferro` (`a_held_run_is_stopped_when_the_ferro_drops`).
  - `pgrep -u pool1 fake-pi && pgrep -u pool2 fake-pi` (both Workspaces held throughout): the pool users' two live `fake-pi`s are
    `nix/boot-test/runs.py:11`; the harness asserts its pool is full instead.
  - The JWT key's first bytes and size (ticket 121/109): moved to `nix/boot-test/boot.py:1-8`, with `realJwtKey = true` on the `boot` check in
    `nix/boot-test.nix:197-199`; the key comment over `testJwtKey` names `boot` now.
  - `unhealthy_ghoul()` (provisioning on every sweep) was setup, not an assertion. Nothing ported needed it: protection runs on every pass whether or not
    provisioning did, and the harness's first pass has already provisioned every Agent.

## Times

- New tests, each alone: 3.3 s (full pool), 5.9 s (parking + stacked), 4.6 s (unreadable repos), 7.3 s (no-progress, edits and comments, 5 Runs),
  4.8 s (multiple assignees); about 26 s together, overlapped in the suite. Against the `sweep` VM check's ~350 s of test script.
- Warm `cargo test`: **9.8 / 10.2 s before** (ticket 126; ticket 110's 4.4 s and ticket 122's 4.7 s were before the harness's 8-Ferro test) → **15.6 s and
  16.4 s after**, 59 tests in the binary. One earlier run of the same suite took 69.6 s: the host was loaded, and 30 s of it was inside the first scenario's
  own Run (measured 11-13 s under the suite's parallel load, 3-4 s alone); not seen in the six runs since.
- `nix build .#checks.x86_64-linux.cargo-test`: checkPhase 35 s, 59 + 6 + 2 tests green, a no-op on the second invocation.
- `nix build .#checks.x86_64-linux.boot` (the check that now takes the real JWT key): 127 s of test script, the key assertions green.
- `nix flake check -L --keep-going`: **all checks passed**, 8 m 13 s, the `sweep` check no longer among them.
