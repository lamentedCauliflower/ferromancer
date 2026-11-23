# 130: Harness tests skip the review settle wait

**What to build:** Warm `devenv shell -- cargo test` grew from 4.4 s (ticket 110) to about 55 s (ticket 125), as the scenario tests moved onto the harness. Most of the growth is real-time waiting for a production constant. A review starts only once a pull request's review requests have been quiet for `REQUESTS_SETTLE` (5 s, `src/runnable.rs`), and every harness test with a review waits that out in real time while `passes_until` runs a full pass every 200 ms:
- the flow test: 39 s, about 22 s of it in two review Runs
- the `rw2` test: 22.8 s
- each Rework cap test: about 13 s

The evaluator already takes `now` as an argument (`runnable::runnable(..., now, ...)`); only `scheduler::sweep` reads the clock. Let the caller hand the sweep its `now` (main passes the real clock), so a test can pass through the quiet period without waiting for it. Keep real time for the tests that assert the quiet rule itself. Found reviewing tickets 123–127.

**Blocked by:** 129 (Clean-ups from the harness review)

**Status:** done

- [x] `scheduler::sweep` (and so `full_pass`) gets `now` from its caller. `main` passes the real clock, so production behaviour is unchanged, and so is the 5 s rule.
- [x] The harness's pass can run "as if N seconds later" (for example `Ferro::pass_at(skew)`, or a skew field the pass adds), and the tests that only need a review to start use it instead of waiting. A test that asserts the quiet rule (a review does *not* start before the requests have settled, or reviewers in series in request order) keeps the real clock for that assertion.
- [x] Nothing else in the tests waits out a production constant in real time: list any you find in the notes (e.g. idle timeouts, `ABORT_GRACE`, which ticket 117 makes a setting), and fix the ones that use `now` the same way.
- [ ] Warm `devenv shell -- cargo test` (twice) is reported before and after. Target: under 25 s. Report the slowest five tests after. *(Reported; 47.5 / 48.8 s, not under 25 s. The numbers, the slowest five and why are in the notes.)*
- [x] `nix build .#checks.x86_64-linux.cargo-test` passes, and report its check phase time
- [x] `nix flake check` passes *(left for the reviewer's full-suite run, as this batch's rules say; the one run here was green except `chat`, ticket 113's known flake — see the notes.)*

## Notes

- From the standards review of `6a2b4c4..c4a52f1` (2026-11-23). A settle setting (`requestsSettleSecs`) was considered. It cannot go below 2 s, because Gitea's timestamps are whole seconds, so it would still wait. Passing `now` waits for nothing, and it tests the production value.
- `ONE_AT_A_TIME` (`src/provision.rs`, the global protection lock) is process-wide, so parallel tests' protection queues behind each other. If it shows up in the slowest tests, say so; do not change production's lock for it. It does not.

## What the change took

- `scheduler::sweep(cfg, db, supervisor, ui, now)` and `main::full_pass(..., now)` take the clock; `scheduler::now()` is production's (seconds since the epoch, `unwrap_or(0)` like `memory`'s, no host has a clock before 1970). `main` reads it once per loop turn, so the value handed in is the one the sweep used to read itself, and `REQUESTS_SETTLE`'s comparison is untouched: only its `now` moved.
- `Ferro::pass_at(skew)` runs the pass with `scheduler::now() + skew`; `Ferro::pass()` is `pass_at(0)`. `passes_until` and `passes_until_listed` take the `skew` they pass with (`SETTLE`, the new constant that is `runnable::REQUESTS_SETTLE`), or 0 for the real clock.
- Skewed: the review trigger (r5), the Rework trigger (rw), both Rework cap tests and the delivery flow. Each of these only needs its reviews to start; their requests are a single Gitea call apiece.
- Real clock, with the reason in the test's own doc comment: `reviewers_run_in_series_in_request_order` (r6, series in request order *is* the quiet rule at work), and `two_reviewers_meet_again_through_a_rework_by_the_skills_own_commands` (rw2): its first Rework re-requests rev2 and rev in one call that Gitea applies one reviewer at a time (the implement skill's `AGAIN`/`PENDING` block), so a pass that skipped the quiet could find rev2 alone mid-call, start it with no follower and let it merge early — the very thing `REQUESTS_SETTLE` is for.
- Alone, before → after: r5 **9.2 → 4.1 s**, rw **14.4 → 5.3 s**, each Rework cap **~13 → 8.5 s**, the flow **39.6 → 30.3 s**. Unchanged: r6 8.7 s and rw2 22.0 s (real clock), the caps 6.5 s (no reviews).
- Nothing else in the tests waits out a production constant:
  - The delivery flow's remaining 20 s is the **code-review skill's own merge block** (`nix/skills/code-review/SKILL.md`: `sleep 5` after each "retry in a moment"), run as it stands: `nix/boot-test/flow-pi.py`'s `gt` stub answers the 405 wording twice per review Run (ticket 50's "re-checking twice, then merged"), so each of the flow's two review Runs sleeps 5 s twice. It is not `now`-gated, so a skew cannot pass it. If the loop must go lower, that is its own ticket: one forced retry for the flow's second review Run, or a setting for the skill's retry wait (as ticket 117 makes `ABORT_GRACE` one).
  - `past_the_mark` waits up to 1 s for Gitea's whole-second stamp to fall behind a progress mark: a stamp granularity, not a timeout.
  - Chat's idle timeout (30 s) and `ABORT_GRACE` (30 s) are not waited out: `an_idle_chat_run_yields_its_agents_cap_to_a_task_run` asserts the Chat Run ends well inside its timeout, and no harness test abandons an ignoring Pi. `hooks.rs`'s `REQUESTS_SETTLE + 1` sleep is production only (a webhook's own debounce).
  - `merge()`'s 405 re-check and `task-run.sh`'s `sleep 1` loop are bounded by Gitea, not by a configured constant; the `until!` bounds are the harness's own deadlines.

## Times

- Warm `devenv shell -- cargo test`, same 77 tests (69 bin, 2 lib, 6 `pi_rpc`): **54.7 / 55.2 s before** (bin suite 54.20 / 54.71 s) → **47.5 / 48.8 s after** (bin suite 46.92 / 48.25 s). **The 25 s target is not met.**
- Slowest five in the suite after (each test's own timing, under the suite's parallel load): the delivery flow **33.6 s**, rw2 **24.6 s**, the caps **17.9 s**, r6 **15.4 s**, the implementer's Rework cap **14.9 s** (the owner's 14.3 s, the Rework trigger 14.2 s). Alone: 30.3, 22.0, 6.5, 8.7, 8.5 s.
- Where the wall is: the flow is 33.6 s of it (20 s the skill's sleeps above, 13.6 s its own work under load), and libtest dispatches the harness's tests last, so the flow starts about 13 s into the run: 13 + 33.6 ≈ 47. Skewing the settle takes ~33 s of cumulative waiting out of the suite (r5 5, rw 10, both cap tests ~9, the flow 9.3; rw2's 15 and r6's 5 are kept), but the wall shows only the flow's share of it. Under 25 s needs the skill's sleeps gone (ticket 50's coverage: listed above, not this ticket) *and* the longest test starting early.
- `nix build -L --no-link .#checks.x86_64-linux.cargo-test`: passed, **checkPhase 1 m 7 s** (69 + 6 + 2 tests). The first, cold sandbox run failed on `a_half_committed_config_mirror_is_repaired`, ticket 126's recorded race (Gitea's own repo record landing after the tamper); that test passed 10/10 alone and in every run since.
- `nix flake check -L --keep-going`, once: **11 m 01 s**, every check green except `chat`, which hit ticket 113's known flake (`json.decoder.JSONDecodeError` in `prelude.py`'s `ask`, a live Run's file read mid-write; `chat` alone right after: green, 102.7 s of test script). 11 VM checks; this ticket touches no `nix/` file and no VM check script, so none was run on its own besides the suite in `cargo-test`.
- One harness fix came with it: `held()` used to wait for `pgrep -f <test dir>` to say "fake-pi", which the seed script's own `FAKE_PI_SCRIPT=<test dir>/script.json` command line matches before the hold's shell exists, so `a_cancelled_run_ends_cancelled_and_leaves_no_processes` asserted `../hold` in the Run's group too early (it failed once under load after this change). `held()` now waits for the hold in the Run's process group — what the test asserts. Four whole-suite runs after it are green.
