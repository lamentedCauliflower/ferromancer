# 33: Global and per-Agent concurrency caps

**What to build:** Ferromancer never exceeds the global concurrent-Run cap or any Agent's own cap. When capacity is short, the oldest Runnable item goes first.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] The evaluator has unit tests for ordering and caps
- [ ] A VM test: five Runnable items with a global cap of two never run more than two at once, and they start oldest first
- [ ] An Agent with a cap of one never has two concurrent Runs
