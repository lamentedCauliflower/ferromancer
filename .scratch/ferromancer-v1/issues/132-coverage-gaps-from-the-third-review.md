# 132: Coverage gaps from the third review

**What to build:** Tickets 128, 129 and 113 restored or tightened test assertions. Reviewing them found a few that are still weaker than the VM checks they replace, or than the ticket asked for. Close each gap, read against the deleted VM scripts (`git show 6a2b4c4:nix/boot-test/<name>.py`). Found reviewing tickets 113, 114 and 128–130.

**Blocked by:** 131 (Main loop fixes from the third review)

**Status:** done

- [x] **Progress marks.** The no-progress test asserts both: exactly one mark row for the repo, and that row is `dev`'s on issue 1, as `sweep.py:131` did (`agent||issue == 'dev1'`). Today `testgitea.rs` around 680 dropped the dev/1 half, though its message still names it.
- [x] **`nopr`'s Run is live while its passes go by.** The unreadable-repo test holds it on the hold file (around 650–652), so "including those with `nopr`'s Run live" is true.
- [x] **Flow order.** The flow test keeps the VM's whole-second window (`date_trunc('second', started_at) <= created_at <= ended_at`, the form ticket 125 had) as well as the Run's own `planned=#3,#4`. It drops the id comparison, which proves nothing, since the PRD always has the lower id.
- [x] **An unhealthy Agent in the review ports too.** The review and Rework-cap ports have an unhealthy Agent from the start, as `review.py:4` and `rework-cap.py:4` had with `unhealthy_ghoul()`, so provisioning's per-pass retry runs beside those flows.
- [x] **One way to make a repo.** `queue()` (around 1458) and the repo at around 474 use `repo()` instead of creating it inline.
- [x] **Two waits as strict as before.** `chat-questions.py:46` waits for exactly 2 again, not at least 2. `runs.py:111` matches `issues=\[{` again, with the `{`.
- [ ] **No partial line counted.** *(Review 2026-11-23: `chat-questions.py:23` was not changed; ticket 134 does it.)* `chat-questions.py:23` parses SSE from `curl -m 3`, and the timeout can cut the last `data:` line, so it parses only whole lines. In `src/testgitea.rs`, `settled` (around 1489) and `tool_out` (around 1396) read whole lines only, by the same rule as `prelude.py`'s `run_events`.
- [x] **The spec matches.** `.scratch/ferromancer-v1/spec.md:104` (story 36) says the Config Mirror is regenerated on every pass, as `GLOSSARY.md` now does.
- [x] `devenv shell -- cargo test` (twice) and `nix build .#checks.x86_64-linux.cargo-test` pass. So do the `chat-questions` and `runs` VM checks.

## Notes

- From the spec and standards reviews of `ebcd66a..a427059` (2026-11-23). Line numbers are at `a427059`.

## What the change took

- **Progress marks.** One query asserts both halves as `sweep.py:131` did: `select agent || issue from progress_marks where repo = 'ferro/quiet'` equals `["dev1"]`, which is one row and it is `dev`'s on issue 1.
- **`nopr`'s Run live.** The unreadable-repo test writes its `hold` file before the first `passes_skipping`, waits for both Runs to be `running`, asserts `nopr`'s still is after the second pair of passes, and removes the hold before closing the issues. So "the skipped list on every pass, including those with `nopr`'s Run live" is what it asserts.
- **Flow order.** Ticket 125's own window is back, unchanged (`date_trunc('second', started_at) <= created_at and ended_at >= created_at`, for ticket #3's `created_at` against the first planner Run) beside `planned=#3,#4`; the id comparison is gone.
- **Unhealthy Agent.** `reviewing_agents()` has the `ghoul`, and a new `unhealthy_ghoul(ferro)` (its Gitea email changed, its token row deleted, then a restart, as the VM's `systemctl restart` was) is called by every review and Rework-cap test and by the full-pool scenario, which used to spell it out. So provisioning retries it on every pass of all six.
- **One way to make a repo.** `queue()` and the eight-Ferro test call `repo()`.
- **Two waits.** `wait_line` takes `exact=True` (`grep -c | -eq`) for `chat-questions.py:46`'s count of 2; `runs.py:111` matches `issues=\[{` again.
- **Whole lines.** One `whole_lines(text)` helper (split on `\n`, drop the last element, the rule of `prelude.py`'s `run_events`) feeds `tool_out` and `settled`.
- **The spec.** Story 36 says "on every pass of the main loop", as `GLOSSARY.md` does.

## Notes

- From the spec and standards reviews of `ebcd66a..a427059` (2026-11-23). Line numbers are at `a427059`.
- Warm `devenv shell -- cargo test`: **47 / 47 s before** (78 tests, ticket 133) → **50.2 s** (that run rebuilt the bin test) and **46.1 s** (bin suite 46.46 / 45.47 s), **78 tests** (70 bin, 2 fake-pi, 6 `pi_rpc`), all green. The ghoul costs each review and cap test one more pass (~0.3 s): r5 4.51 s, r6 9.25 s (both its tests), rw 5.86 s, rw2 22.41 s, both cap tests 10.46 s.
- `nix build -L --no-link .#checks.x86_64-linux.cargo-test`: passed, **checkPhase 1 m 10 s**, 78 tests green; 1 m 16 s including the install phase. The second invocation is a no-op.
- VM checks: `chat-questions` **146.17 s** of test script, `runs` **254.46 s**, both green. They are the two whose scripts changed; `prelude.py`'s `wait_line` change is exercised by both (the `-eq` branch in `chat-questions`, the `-ge` one in `runs`).
- `nix flake check` is left to the reviewer's full-suite run, as this batch's rules say.
