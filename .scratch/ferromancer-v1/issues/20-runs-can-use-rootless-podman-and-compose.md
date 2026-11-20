# 20: Runs can use rootless Podman and compose

**What to build:** Inside a Run, the `docker` and `docker compose` commands work via rootless Podman for the Run's pool user, so Agents can build images and run compose stacks. Container state is wiped with the Workspace.

**Blocked by:** 02 (Spike: rootless Podman compose inside a pasta namespace), 19 (Each Run gets its own pasta namespace), 60 (Diagnose intermittent container start failure under pasta)

**Status:** ready-for-agent

- [ ] A fake-Pi Run builds an image and runs a two-service compose stack with a published port
- [ ] Two concurrent Runs each run a stack publishing the same port without conflict
- [ ] No container or image state from a Run remains for the next Run on that pool user
- [ ] Uses spike 02's Podman settings: `cgroupfs` cgroup manager, file events logger, per-Run `podman system service` socket as `DOCKER_HOST`, and `/run/systemd` masked for aardvark-dns
- [ ] Podman is the patched build from ticket 60: `virtualisation.podman.package = import ./podman.nix pkgs.podman` (`nix/podman.nix`, `nix/podman-netns-thread.patch`). Plain Podman fails the second container's first start through `podman system service`. The pasta netns file stays named `pasta-ns`, never `netns`.
- [ ] A VM test covers the above with no retry wrapper and passes 10 consecutive runs
