# 20: Runs can use rootless Podman and compose

**What to build:** Inside a Run, the `docker` and `docker compose` commands work via rootless Podman for the Run's pool user, so Agents can build images and run compose stacks. Container state is wiped with the Workspace.

**Blocked by:** 02 (Spike: rootless Podman compose inside a pasta namespace), 19 (Each Run gets its own pasta namespace)

**Status:** ready-for-agent

- [ ] A fake-Pi Run builds an image and runs a two-service compose stack with a published port
- [ ] Two concurrent Runs each run a stack publishing the same port without conflict
- [ ] No container or image state from a Run remains for the next Run on that pool user
- [ ] A VM test covers the above
