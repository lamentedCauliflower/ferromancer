# 130: Harness tests skip the review settle wait

**What to build:** Warm `devenv shell -- cargo test` grew from 4.4 s (ticket 110) to about 55 s (ticket 125), as the scenario tests moved onto the harness. Most of the growth is real-time waiting for a production constant. A review starts only once a pull request's review requests have been quiet for `REQUESTS_SETTLE` (5 s, `src/runnable.rs`), and every harness test with a review waits that out in real time while `passes_until` runs a full pass every 200 ms:
- the flow test: 39 s, about 22 s of it in two review Runs
- the `rw2` test: 22.8 s
- each Rework cap test: about 13 s

The evaluator already takes `now` as an argument (`runnable::runnable(..., now, ...)`); only `scheduler::sweep` reads the clock. Let the caller hand the sweep its `now` (main passes the real clock), so a test can pass through the quiet period without waiting for it. Keep real time for the tests that assert the quiet rule itself. Found reviewing tickets 123–127.

**Blocked by:** 129 (Clean-ups from the harness review)

**Status:** ready-for-agent

- [ ] `scheduler::sweep` (and so `full_pass`) gets `now` from its caller. `main` passes the real clock, so production behaviour is unchanged, and so is the 5 s rule.
- [ ] The harness's pass can run "as if N seconds later" (for example `Ferro::pass_at(skew)`, or a skew field the pass adds), and the tests that only need a review to start use it instead of waiting. A test that asserts the quiet rule (a review does *not* start before the requests have settled, or reviewers in series in request order) keeps the real clock for that assertion.
- [ ] Nothing else in the tests waits out a production constant in real time: list any you find in the notes (e.g. idle timeouts, `ABORT_GRACE`, which ticket 117 makes a setting), and fix the ones that use `now` the same way.
- [ ] Warm `devenv shell -- cargo test` (twice) is reported before and after. Target: under 25 s. Report the slowest five tests after.
- [ ] `nix build .#checks.x86_64-linux.cargo-test` passes, and report its check phase time
- [ ] `nix flake check` passes

## Notes

- From the standards review of `6a2b4c4..c4a52f1` (2026-11-23). A settle setting (`requestsSettleSecs`) was considered. It cannot go below 2 s, because Gitea's timestamps are whole seconds, so it would still wait. Passing `now` waits for nothing, and it tests the production value.
- `ONE_AT_A_TIME` (`src/provision.rs`, the global protection lock) is process-wide, so parallel tests' protection queues behind each other. If it shows up in the slowest tests, say so; do not change production's lock for it.
