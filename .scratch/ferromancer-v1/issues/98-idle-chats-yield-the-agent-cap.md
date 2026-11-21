# 98: Idle chats yield the Agent cap

**What to build:** Ticket 33's per-Agent cap (`maxConcurrentRuns`) counts Chat Runs, but the early end of idle Chat Runs (ticket 53, `end_idle_chats`) fires only when the global pool is full. So an Agent with a cap of one and an idle chat holds its only slot until the idle timeout, and its Runnable Task items wait with no sign why. Also, a chat message to an Agent at its cap gets the pool-full 503, which tells the Operator the wrong thing. Found reviewing ticket 33.

**Blocked by:** 33 (Global and per-Agent concurrency caps)

**Status:** ready-for-agent

- [ ] When an Agent is at its cap and has a Runnable Task item, its idle Chat Runs (idle by ticket 53's definition, no pending question) are ended early, as for a full pool
- [ ] A chat message refused by the Agent's cap gets a distinct error the UI shows ("<agent> is at its limit of N Runs"), not the pool-full one
- [ ] A VM test in `caps`: an Agent capped at one with an idle chat gets a Task Run soon after an item becomes Runnable, well before the idle timeout
