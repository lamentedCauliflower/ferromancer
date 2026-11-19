# 42: Cancel a Run

**What to build:** The Operator can cancel a running Run from its detail view. Its unit is killed, the Run is recorded as cancelled, the Claim is released, and a comment is posted on the item.

**Blocked by:** 32 (Run timeout kills the cgroup), 40 (Run detail for finished Runs)

**Status:** ready-for-agent

- [ ] A cancel button on a running Run stops it within seconds
- [ ] The Run is recorded as cancelled, and no processes remain
- [ ] The item gets a comment saying the Run was cancelled
