# 32: Run timeout kills the cgroup

**What to build:** Each Run has a wall-clock timeout from its Agent's limits. On expiry the whole unit is killed, including every process the Run started, and the Run is recorded as timed out.

**Blocked by:** 13 (Run supervisor with Workspace pool)

**Status:** ready-for-agent

- [ ] A fake-Pi Run that spawns background processes and sleeps past its timeout is killed
- [ ] No processes from that Run remain afterwards
- [ ] The Run is recorded as timed_out, and its Claim is released
- [ ] A Run with running containers (ticket 20's `podman system service` and compose stacks) is killed at its timeout at once, with no 90 s stop timeout, and leaves no container processes or mounts; the same fast path serves cancel (ticket 42) (found reviewing ticket 20)
