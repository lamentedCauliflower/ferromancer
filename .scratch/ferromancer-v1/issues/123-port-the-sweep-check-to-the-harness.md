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

**Status:** ready-for-agent

- [ ] Every scenario of `sweep.py` is a Rust test on the ticket 122 harness. A test may hold several scenarios that share setup, but each assertion of the Python keeps its meaning. For one that reads the backend's log (`journalctl ... 'reading ferro/bad failed'`), assert what the pass returns or does instead, or capture the message.
- [ ] A Run that must be live while passes go by ("a second Run would have started during the first") is held, not timed.
- [ ] Some assertions need the VM. `test ! -e /state/workspaces/{user}` (the Workspace is wiped after the Run) is one. Each of these is already covered by another VM check, or moves to one: say which, by file and line, in the notes.
- [ ] `sweep` is the one check that runs Gitea's real JWT key generation (`realJwtKey = true` in its `mk` line, and the key assertion in `sweep.py`, ticket 121), so ticket 109's fix stays tested. Both move to a VM check that stays (e.g. `boot` or `recovery`) before `sweep` goes.
- [ ] The `sweep` check is gone: its `mk` line in `nix/boot-test.nix` and `nix/boot-test/sweep.py`. Fix any comment that points at it, e.g. `review.py`'s and `rework-cap.py`'s headers.
- [ ] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass. Report the new tests' total time (the VM check took about 350 s of test script in the full suite).
- [ ] `nix flake check` passes

## Notes

- `sweep.py`'s sections start at lines 1, 36, 54, 61, 79, 90, 115, 149 and 162 (the comment blocks).
- The pass and the sweep are separate (ADR 0004, `docs/adr/0004-sweep-is-truth-webhook-is-wakeup.md`). Some of these sleeps prove that provisioning or protection changes nothing, so they need the full pass, not just `scheduler::sweep`.
- `full_pass` returns only provisioning's error. `reading {repo} failed, skipping it this sweep` is an `eprintln` inside `scheduler::sweep` (`src/scheduler.rs`, the `Err(e) => eprintln!` in the snapshot loop). To assert which repos were skipped, have the sweep say so: return them, or record them where the test can read them. Never parse stderr. (Review of 110–122.)
