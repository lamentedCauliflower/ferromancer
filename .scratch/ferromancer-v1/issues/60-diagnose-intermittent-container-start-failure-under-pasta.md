# 60: Diagnose intermittent container start failure under pasta

**What to build:** Find and fix the root cause of the flake recorded in spike 02. When a pool user runs `docker compose up -d` inside its namespaces, the second service often fails on its first start with "crun: executable file `sh` not found in $PATH", after a stall of about 60 seconds. It reproduces on both overlay and vfs storage, so the storage driver isn't the cause. The debug log shows "Netns ... still busy" and failed overlay unmounts, but only during cleanup after the failure. `spikes/02-podman-compose/flake_test.nix` reproduces it.

This ticket is numbered after the original set because it was found during the spikes. It blocks ticket 20.

**Blocked by:** 02 (Spike: rootless Podman compose inside a pasta namespace)

**Status:** ready-for-agent

- [ ] A reliable reproduction exists (a loop in the VM test that fails within N attempts)
- [ ] The root cause is identified and written into the spec's Further Notes, under spike 02
- [ ] With the fix applied, the spike 02 compose scenario passes 20 consecutive `up -d` runs with no retry
- [ ] If the fix is a setting or launch change, ticket 20's criteria are updated to include it
