# 83: Workspaces and container storage on disk

**What to build:** A Run's Workspace home and its Podman storage live on the state volume's disk, wiped at the end of the Run, not in RAM. The guest is tmpfs except `/state`, so today every repo clone, build artefact and, since ticket 20, every container image and layer (in `/run/poolN`, capped by `boot.runSize`, 25% of RAM by default) uses the microVM's 2.5 GB of memory, shared by all concurrent Runs. A real `docker build` or a large clone would hit ENOSPC or the OOM killer. Found reviewing ticket 20.

**Blocked by:** 20 (Runs can use rootless Podman and compose)

**Status:** done

- [x] Each pool user's home and Podman graphroot are on `/state` (e.g. `/state/workspaces/poolN/{home,containers}`), created empty at Run start and wiped at Run end, with the same isolation as today (other pool users can't read them)
- [x] Tickets 13, 19 and 20's checks still pass: home empty at start, wiped at end, no state carried to the next Run, `/tmp`, `/dev/shm` and IPC private
- [x] Wiping a Workspace with container layers (files owned by subuids) succeeds, e.g. the root helper removes it, or `podman unshare rm -rf` runs before the unit ends
- [x] The state volume's default size (`state.img`, 10 GiB today) is reconsidered and set from ticket 66's VM options, so Operators can size it for their workloads
- [x] A VM test writes more data in a Run than `/run`'s tmpfs could hold and succeeds
- [x] The end-of-Run wipe is not bounded by the 5 s `TimeoutStopSec` from ticket 32 (it applies to `ExecStopPost` too): a Workspace with gigabytes of layers must still be wiped completely, e.g. by the root helper after the unit is gone, and a VM test shows a large Workspace wiped (found reviewing ticket 32)

## Notes

- A Workspace is `/state/workspaces/<poolN>/{home,containers}`: `/state/workspaces` is 0711 root (a tmpfiles `D` rule, so a crash's leftovers go at boot), each `poolN` directory is 0700 owned by the pool user. `HOME` and the unit's working directory are `.../home`; Podman's graphroot is `.../containers` (`FERRO_CONTAINERS`). Its runroot (sockets, locks, networks) stays in `/run/poolN`. The pool users' passwd homes point at the same place.
- `ferro-run start` does the work, not the unit: under a per-user `flock` (held until the wipe is done, so the next Run on that user starts after it) it removes the Workspace (`rm -rf --one-file-system`, as root, so subuid-owned layers are plain files), creates it empty, runs `systemd-run --wait`, and removes it again from an EXIT trap. No `ExecStartPre`/`ExecStopPost` wipe, so the unit's 5 s `TimeoutStopSec` does not bound it. The Run ends (the backend sees Pi's stream close) only after the wipe, since `ferro-run` holds the pipe until it exits. The pool user comes from the declared pool (validated as before), `/state/workspaces` is root's alone to change, and `rm` does not follow symlinks (the `runs` check plants symlinks to a canary).
- State volume: `vm.stateSize` (GiB, default 40, sparse) now exists in `host.nix` and sizes `state.img`; ticket 66 can keep it with the other `vm` options. It only applies when the image is created.
- New check `workspaces` (`nix/boot-test/workspaces.py`, `workspaces-pi.sh`): the Run writes a file larger than `/run`'s tmpfs (304 MiB vs 240 MiB) and builds an image of about 750 MiB in 1000 files owned by a subuid; the Workspace is 1057 MiB, more than 1000 files and subuid-owned entries, `/run/poolN` 1 MiB. After the Run the Workspace is gone (about 2 s from releasing the hold to a recorded end, wipe included, which does not show a wipe over 5 s: the check cannot make one slow), and the next Run on that user sees an empty home and no images. The test nodes' state disk is 4 GiB.
