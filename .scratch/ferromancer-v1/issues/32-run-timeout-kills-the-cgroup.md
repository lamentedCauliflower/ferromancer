# 32: Run timeout kills the cgroup

**What to build:** Each Run has a wall-clock timeout from its Agent's limits. On expiry the whole unit is killed, including every process the Run started, and the Run is recorded as timed out.

**Blocked by:** 13 (Run supervisor with Workspace pool)

**Status:** done

- [x] A fake-Pi Run that spawns background processes and sleeps past its timeout is killed
- [x] No processes from that Run remain afterwards
- [x] The Run is recorded as timed_out, and its Claim is released
- [x] A Run with running containers (ticket 20's `podman system service` and compose stacks) is killed at its timeout at once, with no 90 s stop timeout, and leaves no container processes or mounts; the same fast path serves cancel (ticket 42) (found reviewing ticket 20)

## Notes

- Per-Agent `runTimeout` (seconds, default 7200), shown as `limits.run_timeout` on the Agent page. `ferro-run start` maps the Agent to it (like the bundle) and sets `RuntimeMaxSec`, `KillMode=control-group` and `TimeoutStopSec=5` on the unit, so every stop (timeout, failure, cancel's `ferro-run stop`) is SIGTERM to the whole cgroup, then SIGKILL after 5 s.
- `timed_out` is detected by the backend's clock: Pi's stream ending (`pi exited before settling`) at or after the Agent's timeout. The unit's `Result=` is not readable (`--collect` drops the unit); the clock cannot misfire early, since the unit starts after the backend's clock does. The Run ends through the normal path (stop, record `timed_out: run timeout of Ns`, release Claim and Workspace).
- Tests: `runs` (a Task Run of `timer`, 20 s timeout, with background servers, killed; Claim, user, home and unit gone; the Workspace is reused) and `containers` (a compose stack of containers that ignore SIGTERM, 60 s timeout; killed 5.6 s past it, including about 1 s before the unit starts, nothing left).
