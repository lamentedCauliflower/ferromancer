# 87: Workspaces cannot fill the state disk

**What to build:** Since ticket 83, Workspaces (homes and container storage) live under `/state/workspaces` on the same filesystem as Postgres (`/state/postgres`), Gitea's repositories (`/state/gitea`) and the Run transcripts. One Run filling the disk (a runaway build, a large image, `yes > file`) makes Postgres and Gitea fail writes, taking the whole factory down, not just that Run. Put Workspaces on their own volume, e.g. a second microvm volume `workspaces.img` mounted at `/state/workspaces` (or `/workspaces`), sized by its own host option next to `vm.stateSize`, so a full Workspace disk fails only Runs. Consider also a per-pool-user limit (ext4 user quotas, or one sparse image per pool user) so one Run can't starve the concurrent ones; if that is too heavy, note it and skip. Found reviewing ticket 83.

**Blocked by:** 83 (Workspaces and container storage on disk)

**Status:** ready-for-agent

- [ ] Workspaces are on a volume separate from Postgres, Gitea and the backend's state, with its own size option (default sensible, sparse)
- [ ] A VM test: a Run fills its Workspace disk; the Run fails or carries on with ENOSPC, while Gitea and the backend still accept writes (e.g. an issue is created and a later Run starts after the wipe)
- [ ] Per-Run limits are either enforced with a test, or noted in the ticket as skipped with the reason
- [ ] The test nodes' disk sizes stay small enough for the checks to run in parallel
