# 98: Idle chats yield the Agent cap

**What to build:** Ticket 33's per-Agent cap (`maxConcurrentRuns`) counts Chat Runs, but the early end of idle Chat Runs (ticket 53, `end_idle_chats`) fires only when the global pool is full. So an Agent with a cap of one and an idle chat holds its only slot until the idle timeout, and its Runnable Task items wait with no sign why. Also, a chat message to an Agent at its cap gets the pool-full 503, which tells the Operator the wrong thing. Found reviewing ticket 33.

**Blocked by:** 33 (Global and per-Agent concurrency caps)

**Status:** done

- [x] When an Agent is at its cap and has a Runnable Task item, its idle Chat Runs (idle by ticket 53's definition, no pending question) are ended early, as for a full pool
- [x] A chat message refused by the Agent's cap gets a distinct error the UI shows ("<agent> is at its limit of N Runs"), not the pool-full one
- [x] A VM test in `caps`: an Agent capped at one with an idle chat gets a Task Run soon after an item becomes Runnable, well before the idle timeout

## Notes

- The evaluator now says which Agents its own cap held back: `runnable` returns `Startable { items, capped }`. An Agent is named only when even its oldest item was dropped, not when the cap was merely filled by items earlier in the same list, so a sweep never gives up a chat for a cap that is not blocking anything.
- The sweep ends those Agents' idle Chat Runs before it starts anything. The wake-up is now per Chat Run (`Live::idle`, an `Arc<Notify>`) instead of one `Notify` for the whole supervisor: the pool-full path still ends every idle chat (`end_idle_chats(None)`), while a cap ends only the capped Agent's (`Some(agent)`), because the pool is not full and another Agent's chat need not give up its Workspace. A Chat Run mid-turn is untouched either way (only current waiters are woken), and the next sweep asks again.
- The chat refusal: the pool's take and the Agent's cap are one `try_acquire`, so its `None` had one sentence for both. `Supervisor::at_cap` reads the held count against the cap after that, and the message endpoint answers 429 "`<agent>` is at its limit of N Runs"; the pool-full 503 keeps "every Workspace is in use". Not atomic with the failed take, but it only chooses the sentence. No web change: the composer prints the body it gets (`failure(r)`).
- Tests: `runnable::tests::the_cap_names_the_agents_it_held_back` (the right Agent is named, and not one whose later item alone was dropped); the `caps` VM check's last section, where `solo` (now chatable in that check) sits idle in a Conversation while an issue is assigned to it: its Chat Run ends `succeeded:settled` inside the 30 s idle timeout (asserted), the Task Run starts after it, the two never overlap (peak 1), and a message to a second Conversation of its own gets the 429 while one Workspace is free. `caps`, `chat`, `chat-questions`, `sweep` and `web` pass, and so does `cargo test`.
