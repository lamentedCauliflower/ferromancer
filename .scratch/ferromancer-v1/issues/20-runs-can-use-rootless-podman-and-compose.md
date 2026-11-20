# 20: Runs can use rootless Podman and compose

**What to build:** Inside a Run, the `docker` and `docker compose` commands work via rootless Podman for the Run's pool user, so Agents can build images and run compose stacks. Container state is wiped with the Workspace.

**Blocked by:** 02 (Spike: rootless Podman compose inside a pasta namespace), 19 (Each Run gets its own pasta namespace), 60 (Diagnose intermittent container start failure under pasta)

**Status:** done

- [x] A fake-Pi Run builds an image and runs a two-service compose stack with a published port
- [x] Two concurrent Runs each run a stack publishing the same port without conflict
- [x] No container or image state from a Run remains for the next Run on that pool user
- [x] Uses spike 02's Podman settings: `cgroupfs` cgroup manager, file events logger, per-Run `podman system service` socket as `DOCKER_HOST`, and `/run/systemd` masked for aardvark-dns
- [x] Podman is the patched build from ticket 60: `virtualisation.podman.package = import ./podman.nix pkgs.podman` (`nix/podman.nix`, `nix/podman-netns-thread.patch`). Plain Podman fails the second container's first start through `podman system service`. The pasta netns file stays named `pasta-ns`, never `netns`.
- [x] A VM test covers the above with no retry wrapper and passes 10 consecutive runs

## Notes

- `ferro-run`'s `runNs` now hands the command to `podmanService` (`nix/guest.nix`) inside the Run's namespaces. It masks `/run/systemd`, writes `containers.conf` (`cgroupfs`, file events logger, file locks) and `storage.conf`, starts `podman system service` on `$XDG_RUNTIME_DIR/podman.sock` and sets `DOCKER_HOST`. Podman's state (storage, networks, config, locks) is in the Run's runtime directory, which goes with the unit, so the home stays empty at start (ticket 19's check) and `/dev/shm` holds only the Run's own files. Podman, `docker` (dockerCompat) and `docker-compose` are system packages, so on the Run's `PATH`.
- The wrapper stays the parent of the Run's command and ends with `podman rm -fa -t 0` and a kill of the service. Without it, a container left running ignores the unit's SIGTERM and the stop times out after 90 s, which fails the Run.
- Offline images: the `containers` check (`nix/boot-test/containers-pi.sh`) runs `docker build` of a `FROM scratch` image with a static busybox (`pkgsStatic.busybox`) copied in, then a two-service compose stack on that local image (`pull_policy: never`).
- Ticket 73's rule needed no change: containers reach the `outside` node through the Run's pasta, and the blocked address is still refused from inside a container.
- The `containers` check passes 10 consecutive runs without a retry wrapper: one in the parallel build of all eight VM checks, then nine `nix build --rebuild`.
