# 100: Webhook latency check under load

**What to build:** The `webhook` check's wake-up latency assertion failed once at 16.65 s when all checks ran in parallel (16 VMs), and passed with `--max-jobs 6`. A fixed wall-clock bound is load-sensitive. Make the assertion prove the webhook did the waking without a tight wall-clock bound, e.g. compare against the periodic sweep interval (600 s in that test) with a generous margin, or assert the sweep was triggered by a delivery (a log line or counter) rather than by time. Found reviewing ticket 36.

**Blocked by:** 31 (Webhook wake-up)

**Status:** ready-for-agent

- [ ] The assertion no longer depends on host load, and still fails if the webhook stops waking the sweep
- [ ] `webhook` passes 5 times in a row under ticket 84's load
