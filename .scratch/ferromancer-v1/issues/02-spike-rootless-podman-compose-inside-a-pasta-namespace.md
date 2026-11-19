# 02: Spike: rootless Podman compose inside a pasta namespace

**What to build:** Prove that a pool user can run rootless Podman, through the Docker-compatible CLI, including `docker compose up` with a published port, from inside its pasta namespace.

**Blocked by:** 01 (Spike: isolate a pool user's network with pasta)

**Status:** ready-for-agent

- [x] A two-service compose project comes up as a pool user inside a pasta namespace
- [x] A published port is reachable from the same namespace and not from another pool user's namespace
- [x] Image pulls work from inside the namespace
- [x] Finding recorded in the spec's Further Notes, including any required subuid/subgid or storage settings
