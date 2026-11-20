# 83: Workspaces and container storage on disk

**What to build:** A Run's Workspace home and its Podman storage live on the state volume's disk, wiped at the end of the Run, not in RAM. The guest is tmpfs except `/state`, so today every repo clone, build artefact and, since ticket 20, every container image and layer (in `/run/poolN`, capped by `boot.runSize`, 25% of RAM by default) uses the microVM's 2.5 GB of memory, shared by all concurrent Runs. A real `docker build` or a large clone would hit ENOSPC or the OOM killer. Found reviewing ticket 20.

**Blocked by:** 20 (Runs can use rootless Podman and compose)

**Status:** ready-for-agent

- [ ] Each pool user's home and Podman graphroot are on `/state` (e.g. `/state/workspaces/poolN/{home,containers}`), created empty at Run start and wiped at Run end, with the same isolation as today (other pool users can't read them)
- [ ] Tickets 13, 19 and 20's checks still pass: home empty at start, wiped at end, no state carried to the next Run, `/tmp`, `/dev/shm` and IPC private
- [ ] Wiping a Workspace with container layers (files owned by subuids) succeeds, e.g. the root helper removes it, or `podman unshare rm -rf` runs before the unit ends
- [ ] The state volume's default size (`state.img`, 10 GiB today) is reconsidered and set from ticket 66's VM options, so Operators can size it for their workloads
- [ ] A VM test writes more data in a Run than `/run`'s tmpfs could hold and succeeds
- [ ] The end-of-Run wipe is not bounded by the 5 s `TimeoutStopSec` from ticket 32 (it applies to `ExecStopPost` too): a Workspace with gigabytes of layers must still be wiped completely, e.g. by the root helper after the unit is gone, and a VM test shows a large Workspace wiped (found reviewing ticket 32)
