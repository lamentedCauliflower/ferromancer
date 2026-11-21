# 99: Flaky VM checks

**What to build:** The `web` VM check failed once on its SSE reconnect (`Last-Event-ID`) assertion while ticket 75 was verified, and passed on rerun; it looks like a race in the test, not the product, but that is unproven. Reproduce it under load (ticket 84's method), find whether the backend can drop or duplicate a line across a reconnect or the test reads too early, and fix the root cause. Also: `src/testdb.rs` (ticket 75) is compiled into the non-test build and warns as dead code; gate it with `#[cfg(test)]`. Found reviewing ticket 75.

**Blocked by:** 75 (Workspace users get fixed uids)

**Status:** ready-for-agent

- [ ] The failure is reproduced under load, or the attempts are recorded with the best hypothesis
- [ ] Root cause fixed (product: with a test that fails without the fix; test: a correct wait condition, not a longer sleep)
- [ ] `web` passes 5 times in a row under load
- [ ] `cargo build` (non-test) has no dead-code warnings from `testdb`
- [ ] Also fixed, with the same method, the two flakes seen verifying ticket 85: `sweep`'s `ferro/bad` assertion (a race) and `web`'s chat event-count assertion; each passes 5 times in a row under load (found reviewing ticket 85)
