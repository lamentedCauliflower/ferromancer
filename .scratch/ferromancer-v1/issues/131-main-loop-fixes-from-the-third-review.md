# 131: Main loop fixes from the third review

**What to build:** Ticket 114 gave the backend's ctl socket `POST /pass`, and ticket 130 moved the sweep's clock to its caller. Reviewing both found changes to production that the tickets said would not happen, plus a pre-existing risk that `/pass` now exposes. Fix them in `src/main.rs`, `src/scheduler.rs` and `src/provision.rs`, keeping what 114 and 130 built. Found reviewing tickets 113, 114 and 128–130.

**Blocked by:** 114 (Sweep on request for the checks), 130 (Harness tests skip the review settle wait)

**Status:** ready-for-agent

- [ ] **No sweep before the first good pass.** A failed provisioning now waits for its 5 s retry inside the loop's `select!`, and a wake-up there runs a bare sweep (`main.rs` around 99–101). That can happen before provisioning ever succeeded, and so before `announce_interrupted`. It breaks `full_pass`'s own rule: "before the first sweep starts the items again". The old `sleep(5); continue` never swept until a pass had gone through. Wake-ups run the sweep only once a full pass has succeeded.
- [ ] **No extra sweep after a requested pass.** After the `/pass` arm, the loop goes back to the top and runs one more sweep, so each request also acts as a wake-up. It does not any more.
- [ ] **A closed channel turns its arm off.** `reply = pass_rx.recv() => if let Some(reply) = reply` spins on `None` if the ctl server ever drops its sender. Use `Some(reply) = pass_rx.recv() =>`.
- [ ] **The answer says whether the pass failed.** `full_pass` logs a failed protection or sweep and returns `Ok`, so `/pass` answers 204 for a pass whose sweep failed. A check's `sweeps(3)` followed by "nothing started" then passes without testing anything. The loop still only logs those failures, as before. But a requested pass answers 500, with what failed, when any part of it failed: provisioning, protection or the sweep.
- [ ] **The clock is read where it was.** Before ticket 130, `scheduler::sweep` read the clock itself, after its database and Gitea reads. Now `main` reads it before provisioning and protection (`main.rs` around 101 and 145), so reviews wait 5 s plus the length of the pass. The sweep takes a `skew` in seconds instead: production passes 0, the harness its `SETTLE`. It reads `now() + skew` at the line where it read `now()` before. `scheduler::now()` reuses `memory::now()` (`src/memory.rs`) instead of copying it.
- [ ] **No call to Gitea hangs the loop.** `provision::gitea`'s `reqwest::Client` has no timeout, so one hung Gitea call stops the sweep loop, and every `/pass` caller with it. Give it a timeout long enough for the Config Mirror's `contents` commit. Measure that commit in the harness and allow plenty of margin, e.g. 60 s. Give `sweeps()`'s curl (`nix/boot-test/prelude.py`) one too.
- [ ] **The docstring is right.** `sweeps()`'s docstring (`prelude.py` around 85) says it waits for "periodic" passes. These are requested passes, which never move `due`.
- [ ] **The loop is tested where cheap.** If the loop's turn can be driven from the harness without a timer, cover the first two criteria with a test. If not, say why in the notes and show them in the `boot` VM check's journal, e.g. a wake-up delivered while provisioning fails starts no Run.
- [ ] `devenv shell -- cargo test`, `nix build .#checks.x86_64-linux.cargo-test`, and the `boot`, `web` and `webhook` VM checks pass

## Notes

- From the reviews of `ebcd66a..a427059` (2026-11-23). Line numbers are at `a427059`.
- What already holds and must keep holding:
  - A request arriving mid-pass is answered by the next pass, not the one in flight.
  - Passes never overlap.
  - The route is only on the ctl Unix socket.
  - A webhook wake-up runs only the sweep.
  - The periodic `due` moves only after a periodic pass.
