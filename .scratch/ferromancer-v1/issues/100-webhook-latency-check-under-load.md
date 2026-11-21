# 100: Webhook latency check under load

**What to build:** The `webhook` check's wake-up latency assertion failed once at 16.65 s when all checks ran in parallel (16 VMs), and passed with `--max-jobs 6`. A fixed wall-clock bound is load-sensitive. Make the assertion prove the webhook did the waking without a tight wall-clock bound, e.g. compare against the periodic sweep interval (600 s in that test) with a generous margin, or assert the sweep was triggered by a delivery (a log line or counter) rather than by time. Found reviewing ticket 36.

**Blocked by:** 31 (Webhook wake-up)

**Status:** done

- [x] The assertion no longer depends on host load, and still fails if the webhook stops waking the sweep
- [x] `webhook` passes 5 times in a row under ticket 84's load

## Notes

- The backend now logs `sweep: woken early` when a wake-up (a delivery, or an unpause) ends the sleep before the periodic pass is due. The `webhook` check counts that line before an assignment / review request and asserts the count grew once the Run started, and that the Run started within 120 s (periodic sweep: 600 s). The protection of a new repository (done by the hook handler itself, not the sweep) has the same 120 s bound. The review lower bound (4 s, the quiet period) stays.
- Fails without the wake-up: with `h.wake.notify_one()` commented out in `hooks::deliver`, the check failed at the assignment, `AssertionError: (591.2, 0, 0)`: the Run only started when the periodic sweep came, 591 s later, with no `woken early` line. Not committed.
- After the change `webhook` built once, then passed 5 of 5 `--rebuild` runs with 32 busy-loop processes on the 16-core host (Run started 1.0 to 1.9 s after the assignment, review Run 7.2 to 7.6 s). All other VM checks and `cargo test` pass.
