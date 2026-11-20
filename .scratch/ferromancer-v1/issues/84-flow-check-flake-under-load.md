# 84: Flow check flake under load

**What to build:** In one run of all eight VM checks built together, `flow` failed on `count(runs) == 7 and count(claims) == 0`. It passed alone and on the next full run, and it failed before the assertion had a message, so nothing shows whether it saw an 8th Run (a duplicate, which would be a real scheduler bug), a Claim not yet released, or a Run still going. Reproduce under load and find the cause. Found reviewing ticket 27.

**Blocked by:** 27 (No-progress rule)

**Status:** ready-for-agent

- [ ] The flake is reproduced, e.g. `flow` built 10+ times alongside the other checks or with the VM's CPUs throttled, and the failure's Run and Claim rows are captured (the assertion now prints them)
- [ ] The root cause is named: a test race (fix the test's wait, not by adding a sleep) or a product bug (fix it, with a unit or VM test that fails without the fix)
- [ ] `flow` passes 10 consecutive times under the same load
