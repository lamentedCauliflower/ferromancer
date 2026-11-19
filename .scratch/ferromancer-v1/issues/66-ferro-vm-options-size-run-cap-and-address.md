# 66: Ferro VM options: size, run cap and address

**What to build:** The spec's `vm` options exist and are used. The Operator can set vCPU and memory, which default to 4 and 8 GiB, and the global maximum of concurrent Runs, which defaults to 4. Today VM size is fixed at 2 vCPU and 2.5 GiB, and no ticket owned these options. The Ferro's `address` must be set explicitly, because a `localhost` default puts unusable clone URLs into Gitea. Found while reviewing ticket 03.

**Blocked by:** 03 (Boot a microVM with Postgres and Gitea)

**Status:** ready-for-agent

- [x] `vm.maxConcurrentRuns` exists with default 4 and sizes the Workspace pool (landed with ticket 13)
- [ ] `vm.vcpu` and `vm.memory` exist with the spec defaults (4 and 8 GiB) and reach the microVM
- [ ] Memory values that hit the known qemu hang at exactly 2 GiB are avoided or rejected with a message
- [ ] `address` has no default, so building without it fails with a clear message
- [ ] The runner check builds with non-default values
