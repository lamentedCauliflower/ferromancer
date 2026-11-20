# 87: Workspaces cannot fill the state disk

**What to build:** Since ticket 83, Workspaces (homes and container storage) live under `/state/workspaces` on the same filesystem as Postgres (`/state/postgres`), Gitea's repositories (`/state/gitea`) and the Run transcripts. One Run filling the disk (a runaway build, a large image, `yes > file`) makes Postgres and Gitea fail writes, taking the whole factory down, not just that Run. Put Workspaces on their own volume, e.g. a second microvm volume `workspaces.img` mounted at `/state/workspaces` (or `/workspaces`), sized by its own host option next to `vm.stateSize`, so a full Workspace disk fails only Runs. Consider also a per-pool-user limit (ext4 user quotas, or one sparse image per pool user) so one Run can't starve the concurrent ones; if that is too heavy, note it and skip. Found reviewing ticket 83.

**Blocked by:** 83 (Workspaces and container storage on disk)

**Status:** done

- [x] Workspaces are on a volume separate from Postgres, Gitea and the backend's state, with its own size option (default sensible, sparse)
- [x] A VM test: a Run fills its Workspace disk; the Run fails or carries on with ENOSPC, while Gitea and the backend still accept writes (e.g. an issue is created and a later Run starts after the wipe)
- [x] Per-Run limits are either enforced with a test, or noted in the ticket as skipped with the reason
- [x] The test nodes' disk sizes stay small enough for the checks to run in parallel

## Notes

- Layout: a second microvm volume, `workspaces.img`, mounted at `/state/workspaces` (nested in `/state`, so every path in `ferro-run` and the tests is unchanged). `vm.workspacesSize` (GiB, default 40, sparse) sizes it; `vm.stateSize` is back to 10 GiB, since it now holds only Gitea, Postgres and the Run transcripts. Both apply only when the image is created. The tmpfiles `D /state/workspaces 0711 root root` rule is kept: it sets the volume root's mode and empties it at boot, so a fresh mkfs per boot was not needed. `ferro-run`'s `rm -rf --one-file-system "$ws"` works on `/state/workspaces/<pool user>`, inside the volume, and cannot leave it. An existing deployment's old `/state/workspaces` directory on `state.img` is shadowed by the mount, and whatever it held stays on `state.img` until removed before the upgrade.
- Test nodes: `emptyDiskImages = [ 1024 workspacesMiB ]`, vda for `/state` and vdb for `/state/workspaces`, 1 GiB each by default and 2 GiB for `workspaces` (its first part builds a 1057 MiB Workspace). That is 2 GiB per node, 3 GiB for `workspaces`, down from 4 GiB. RAM is unchanged. `workspaces.py` now also fills the volume: the Run's `dd` gets "No space left on device" and `df` shows under 5 MiB available on the volume and 500 MiB or more on `/state`; meanwhile Gitea creates a repository and an issue, the backend records a second Run, and the first Run's transcript is written (all on `/state`). After the wipe the space is free again and two later Runs, one per pool user, start with an empty home.
- Per-Run limits: skipped. ext4 project quotas (not user quotas: layers are owned by subuids, a project ID on the Workspace directory is inherited by every file in it whatever its owner) look feasible, since the guest kernel has quota support and the volume would be made with `mkfsExtraArgs = [ "-O" "quota,project" "-E" "quotatype=prjquota" ]`, but I did not prototype it, for these reasons:
  - The NixOS test driver cannot format a node's disk with options (`fileSystems.<name>.formatOptions` was removed), so the test nodes would need a separate pre-mount format unit that differs from the microVM's path, and the check would not test what production does.
  - `ferro-run` would gain `chattr -p`/`+P` and `setquota -P` (new tools in a strict root helper, and a new way for a Run to fail to start) plus a guest option carrying the size.
  - A cap of `workspacesSize / maxConcurrentRuns` (the only one that guarantees no starving) makes one Run's ceiling 10 GiB of the default 40, and makes the volume-full case this ticket guards against unreachable; a larger cap lets one Run starve the others again. That is a policy for the Operator to choose, and a ticket of its own.
  - What fills the volume only fails Runs, which is what this ticket guarantees.
