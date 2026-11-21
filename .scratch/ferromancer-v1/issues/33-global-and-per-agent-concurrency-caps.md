# 33: Global and per-Agent concurrency caps

**What to build:** Ferromancer never exceeds the global concurrent-Run cap or any Agent's own cap. When capacity is short, the oldest Runnable item goes first.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** done

- [x] The evaluator has unit tests for ordering and caps
- [x] A VM test: five Runnable items with a global cap of two never run more than two at once, and they start oldest first
- [x] An Agent with a cap of one never has two concurrent Runs

## Notes

- Ordering key: the item's creation time (`created_at` of the issue or pull request), then repo, then number. The spec says "oldest item first", the glossary has no "became Runnable" time, and Gitea gives no such timestamp (an item turns Runnable by a blocker closing, a review request settling, an Operator comment), so creation is the only stable, stateless reading. Timestamps are whole seconds, so ties are common and the tie-break makes the order independent of Gitea's listing order.
- Per-Agent cap: `agents.<name>.maxConcurrentRuns` (null or a positive integer), default null: no cap of its own, only the global one (`vm.maxConcurrentRuns`, ticket 66). Not defaulting to 1, because an Agent that reviews and implements, or is chatted with while it works, would otherwise stall. It counts the Agent's Task Runs and Chat Runs together (the spec's "per-Agent concurrency comes from Run rows" draws no line between them). It shows on the Agent page's `limits` as `max_concurrent_runs`.
- Evaluator stays pure: `runnable` takes `live` (Runs per Agent) and `cap` (per Agent), sorts, then drops an Agent's items beyond its cap, so a capped Agent never holds back another's. The global cap is the Workspace pool: the sweep starts the ordered list until `try_workspace` finds the pool full, then asks the idle Chat Runs to end (ticket 53) and stops.
- No race past either cap. The pool is a semaphore plus a per-Agent count under one lock, so `try_workspace(agent)` checks the Agent's cap and takes the Workspace in one step; the Chat Run start (`Supervisor::chat`) goes through the same call, so a chat message and the sweep cannot both take an Agent's last slot (a message to an Agent at its cap gets the 503 it gets for a full pool). Two sweeps cannot overlap either: `sweep` is called only from the one loop in `main`, and a webhook wake-up (ticket 31) is just another turn of that loop (the `Notify` keeps one permit); the Claim insert is atomic regardless. Runs started by hand over the ctl socket wait for a Workspace but ignore the Agent's cap; they are counted.
- Not done: an idle Chat Run of an Agent at its cap holds that Agent's slot until its idle timeout, and the early end for waiting work (ticket 53) fires only when the pool is full, so a capped chatable Agent's Task Runs wait for it. Ending idle Chat Runs when an item is held back by a cap would need the evaluator to say so. (Done in ticket 98: the evaluator names those Agents.)
- Tests: `runnable` unit tests (`oldest_by_creation_then_repo_then_number`, `an_agents_cap_counts_its_live_runs_and_the_ones_starting`, `a_capped_agent_does_not_hold_back_the_others`), `supervisor::tests::an_agents_cap_and_the_global_one_both_hold`, and the `caps` VM check (its own check: `sweep` is already long). `caps`: five Runnable items for `dev` with the node's global cap of 2, held Runs, sampled over about four sweeps: exactly two run, the two oldest, and Runs 3 to 5 start in order; peak overlap read back from the `runs` intervals is 2. `solo` (cap 1) with two items and a free Workspace runs one; a newer `dev` item starts at once beside it; `solo`'s second runs only after its first (peak 1).
