# 60: Diagnose intermittent container start failure under pasta

**What to build:** Find and fix the root cause of the flake recorded in spike 02. When a pool user runs `docker compose up -d` inside its namespaces, the second service often fails on its first start with "crun: executable file `sh` not found in $PATH", after a stall of about 60 seconds. It reproduces on both overlay and vfs storage, so the storage driver isn't the cause. The debug log shows "Netns ... still busy" and failed overlay unmounts, but only during cleanup after the failure. `spikes/02-podman-compose/flake_test.nix` reproduces it.

This ticket is numbered after the original set because it was found during the spikes. It blocks ticket 20.

**Blocked by:** 02 (Spike: rootless Podman compose inside a pasta namespace)

**Status:** done

- [x] A reliable reproduction exists (a loop in the VM test that fails within N attempts): `nix-build spikes/02-podman-compose/flake_test.nix --arg patched false` fails on the first `up -d` (N = 1)
- [x] The root cause is identified and written into the spec's Further Notes, under spike 02
- [x] With the fix applied, the spike 02 compose scenario passes 20 consecutive `up -d` runs with no retry (`flake_test.nix --arg patched true`, on the production launch recipe and unit settings, not through `ferro-run` itself: Podman is not in the guest until ticket 20)
- [x] If the fix is a setting or launch change, ticket 20's criteria are updated to include it (the fix is a Podman patch, so ticket 20 now requires it)

## Notes

Root cause (evidence: after the first container, one thread of `podman system service` had a different mount namespace from the rest): Podman's rootless network setup leaks a private mount namespace onto a reusable Go thread (details in the spec, Further Notes, spike 02). Fix: `nix/podman-netns-thread.patch` via `nix/podman.nix`.

Ruled out, with evidence:
- Storage driver: the first failure was already seen on overlay and `vfs` (spike); the leak is in network setup, not storage.
- Parallel pull or extraction: the image was pulled once before `up`, and two plain `podman run` of the same image from the CLI never failed (0 of 16), while two `podman --remote run` through the service failed every time.
- `PATH` or image `Env`: `docker inspect` of the failed container showed `PATH=/bin`, the same as the working one's; the failure is an empty rootfs in `crun`'s view.
- The 60 s: it is `UnmountNS`' 6000 x 10 ms retry of `os.Remove` on the container's netns file, a consequence.
- `/dev/shm`, `PrivateTmp`, `PrivateIPC`, `RuntimeDirectory`: the production unit settings reproduce it identically, and the patch fixes it with them on.
- Concurrency between Runs or a shared graphroot: one pool user alone fails.

Also found: production's `runNs` named the pasta netns file `$XDG_RUNTIME_DIR/netns`, which clashes with Podman's netns directory ("mkdir /run/pool1/netns: not a directory"); renamed to `pasta-ns` in `nix/guest.nix`.
