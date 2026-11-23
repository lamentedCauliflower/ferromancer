# 132: Coverage gaps from the third review

**What to build:** Tickets 128, 129 and 113 restored or tightened test assertions. Reviewing them found a few that are still weaker than the VM checks they replace, or than the ticket asked for. Close each gap, read against the deleted VM scripts (`git show 6a2b4c4:nix/boot-test/<name>.py`). Found reviewing tickets 113, 114 and 128–130.

**Blocked by:** 131 (Main loop fixes from the third review)

**Status:** ready-for-agent

- [ ] **Progress marks.** The no-progress test asserts both: exactly one mark row for the repo, and that row is `dev`'s on issue 1, as `sweep.py:131` did (`agent||issue == 'dev1'`). Today `testgitea.rs` around 680 dropped the dev/1 half, though its message still names it.
- [ ] **`nopr`'s Run is live while its passes go by.** The unreadable-repo test holds it on the hold file (around 650–652), so "including those with `nopr`'s Run live" is true.
- [ ] **Flow order.** The flow test keeps the VM's whole-second window (`date_trunc('second', started_at) <= created_at <= ended_at`, the form ticket 125 had) as well as the Run's own `planned=#3,#4`. It drops the id comparison, which proves nothing, since the PRD always has the lower id.
- [ ] **An unhealthy Agent in the review ports too.** The review and Rework-cap ports have an unhealthy Agent from the start, as `review.py:4` and `rework-cap.py:4` had with `unhealthy_ghoul()`, so provisioning's per-pass retry runs beside those flows.
- [ ] **One way to make a repo.** `queue()` (around 1458) and the repo at around 474 use `repo()` instead of creating it inline.
- [ ] **Two waits as strict as before.** `chat-questions.py:46` waits for exactly 2 again, not at least 2. `runs.py:111` matches `issues=\[{` again, with the `{`.
- [ ] **No partial line counted.** `chat-questions.py:23` parses SSE from `curl -m 3`, and the timeout can cut the last `data:` line, so it parses only whole lines. In `src/testgitea.rs`, `settled` (around 1489) and `tool_out` (around 1396) read whole lines only, by the same rule as `prelude.py`'s `run_events`.
- [ ] **The spec matches.** `.scratch/ferromancer-v1/spec.md:104` (story 36) says the Config Mirror is regenerated on every pass, as `GLOSSARY.md` now does.
- [ ] `devenv shell -- cargo test` (twice) and `nix build .#checks.x86_64-linux.cargo-test` pass. So do the `chat-questions` and `runs` VM checks.

## Notes

- From the spec and standards reviews of `ebcd66a..a427059` (2026-11-23). Line numbers are at `a427059`.
