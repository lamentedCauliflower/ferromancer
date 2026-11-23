# 131: Main loop fixes from the third review

**What to build:** Ticket 114 gave the backend's ctl socket `POST /pass`, and ticket 130 moved the sweep's clock to its caller. Reviewing both found changes to production that the tickets said would not happen, plus a pre-existing risk that `/pass` now exposes. Fix them in `src/main.rs`, `src/scheduler.rs` and `src/provision.rs`, keeping what 114 and 130 built. Found reviewing tickets 113, 114 and 128–130.

**Blocked by:** 114 (Sweep on request for the checks), 130 (Harness tests skip the review settle wait)

**Status:** done

- [x] **No sweep before the first good pass.** A failed provisioning now waits for its 5 s retry inside the loop's `select!`, and a wake-up there runs a bare sweep (`main.rs` around 99–101). That can happen before provisioning ever succeeded, and so before `announce_interrupted`. It breaks `full_pass`'s own rule: "before the first sweep starts the items again". The old `sleep(5); continue` never swept until a pass had gone through. Wake-ups run the sweep only once a full pass has succeeded.
- [x] **No extra sweep after a requested pass.** After the `/pass` arm, the loop goes back to the top and runs one more sweep, so each request also acts as a wake-up. It does not any more.
- [x] **A closed channel turns its arm off.** `reply = pass_rx.recv() => if let Some(reply) = reply` spins on `None` if the ctl server ever drops its sender. Use `Some(reply) = pass_rx.recv() =>`.
- [x] **The answer says whether the pass failed.** `full_pass` logs a failed protection or sweep and returns `Ok`, so `/pass` answers 204 for a pass whose sweep failed. A check's `sweeps(3)` followed by "nothing started" then passes without testing anything. The loop still only logs those failures, as before. But a requested pass answers 500, with what failed, when any part of it failed: provisioning, protection or the sweep.
- [x] **The clock is read where it was.** Before ticket 130, `scheduler::sweep` read the clock itself, after its database and Gitea reads. Now `main` reads it before provisioning and protection (`main.rs` around 101 and 145), so reviews wait 5 s plus the length of the pass. The sweep takes a `skew` in seconds instead: production passes 0, the harness its `SETTLE`. It reads `now() + skew` at the line where it read `now()` before. `scheduler::now()` reuses `memory::now()` (`src/memory.rs`) instead of copying it.
- [x] **No call to Gitea hangs the loop.** `provision::gitea`'s `reqwest::Client` has no timeout, so one hung Gitea call stops the sweep loop, and every `/pass` caller with it. Give it a timeout long enough for the Config Mirror's `contents` commit. Measure that commit in the harness and allow plenty of margin, e.g. 60 s. Give `sweeps()`'s curl (`nix/boot-test/prelude.py`) one too.
- [x] **The docstring is right.** `sweeps()`'s docstring (`prelude.py` around 85) says it waits for "periodic" passes. These are requested passes, which never move `due`.
- [x] **The loop is tested where cheap.** If the loop's turn can be driven from the harness without a timer, cover the first two criteria with a test. If not, say why in the notes and show them in the `boot` VM check's journal, e.g. a wake-up delivered while provisioning fails starts no Run.
- [x] `devenv shell -- cargo test`, `nix build .#checks.x86_64-linux.cargo-test`, and the `boot`, `web` and `webhook` VM checks pass

## Notes

- From the reviews of `ebcd66a..a427059` (2026-11-23). Line numbers are at `a427059`.
- What already holds and must keep holding:
  - A request arriving mid-pass is answered by the next pass, not the one in flight.
  - Passes never overlap.
  - The route is only on the ctl Unix socket.
  - A webhook wake-up runs only the sweep.
  - The periodic `due` moves only after a periodic pass.

## What the change took

- The loop's turns moved out of `main` into `struct Loop` in `src/main.rs` (`new`, `turn`, `woken`, `pass`), and `main` is only the `select!` over them. It was the one way to test the loop without a timer: the turns need `main`'s whole process (the pool, its migrations, the Config file, both listeners), so a test that ran `main` would be a VM check. `Loop::turn` is the only place a pass starts and the only place `due` moves; the old top-of-loop `else if sweep` is gone, which is what ran an extra sweep after every pass, a requested one included. A wake-up is the only other thing that ever sweeps, and only once `passed` is set (a full pass went through: `announce_interrupted` has run, so the items an earlier backend left are commented before a sweep can start them again). `main` no longer reads the clock; the sweep does, at the line where it did before ticket 130.
- `full_pass` returns `Result<Vec<String>, Failed>`, `Failed { provisioning, why }`: provisioning is the loop's 5 s retry, as before, and protection's or the sweep's failure waits for the interval; `why` is the log line the loop still writes, unchanged, and `/pass`'s 500 body (it answered 204 for a failed protection or sweep before). The route's arm is `Some(reply) = pass_rx.recv()`, so a dropped sender disables it instead of spinning on `None`.
- `scheduler::sweep(…, skew: i64)` reads `now() + skew` where it read `now()` before ticket 130 (after its database and Gitea reads, just before the evaluator), and `scheduler::now()` is `memory::now() as i64`, so the two clocks cannot read a pre-1970 clock differently. The harness's `Ferro::pass_at(skew)` passes `skew` straight through; production's skew is 0 (`Loop::pass`).
- `provision::gitea` builds its `Client` with a 60 s timeout for every call (it had none: one hung call stopped the sweep loop and every `/pass` caller with it). `sweeps()`'s curl gets `--max-time 180` on top, so a hung pass fails a check instead of hanging it, and its docstring now says these are requested passes that move no interval.
- Tests: `the_loop_sweeps_on_a_wake_up_only_after_a_pass_and_never_on_the_way_round` drives `Loop` turn by turn against a real Gitea: a wake-up before the first pass starts no Run (the issue is startable, so a sweep would); the next turn is the pass, which starts it; a requested pass then an item that becomes startable afterwards, and the next turn (nothing due) runs no pass and no sweep; a wake-up then does sweep and starts it; and with the Operator's token gone a pass answers `Err` saying provisioning failed. `boot.py` also asks for a pass with provisioning broken and asserts the ctl route answers 500 with that sentence in the body (a check's `curl -sf` then fails, level with `sweeps()`'s docstring).

## Times

- The Config Mirror's one `contents` commit, measured in the harness (instrumented in a throwaway worktree, `MIRROR COMMIT 1 files took …`): **270 ms and 252 ms** over two passes of a scenario test. The 60 s timeout is 200× that; a whole sweep interval fits in it.
- Warm `devenv shell -- cargo test`: **48.6 s** (70 + 6 + 2 tests, all green; ticket 130's before/after was 54.7 / 48.8 s, and this adds one ~4 s test). `nix build .#checks.x86_64-linux.cargo-test`: **1 m 15 s** of checkPhase (1 m 05 s and 1 m 12 s on the two earlier runs).
- VM checks, test script time: `boot` **122.86 s** (119.52 s on the earlier run, before the 500 assertion), `web` **134.90 s**, `webhook` **82.35 s**; ticket 114 measured `boot` 125.16 / 114.75 s, `web` 143.12 / 132.16 s, `webhook` 85.35 s. Unchanged within noise: the one sweep a pass no longer runs is a few Gitea reads.
- `nix flake check` was left to the reviewer's full-suite run, as this batch's rules say.
