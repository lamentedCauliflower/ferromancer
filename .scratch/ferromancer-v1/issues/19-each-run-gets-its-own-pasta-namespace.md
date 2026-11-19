# 19: Each Run gets its own pasta namespace

**What to build:** Every Run's processes start inside their own user, mount and network namespaces, with pasta attached to the network namespace. Services and ports a Run binds are private to it. Outbound internet works, and the only guest service a Run can reach is Gitea.

Use spike 02's launch recipe, not spike 01's plain `pasta -- <cmd>`, because the plain form cannot host Podman. The recipe is: `unshare --user --map-root-user --map-auto --mount`, then a network namespace created by bind mount, then `pasta --netns`. Pass pasta `-t none -u none -U none` so nothing is auto-forwarded to the guest. Add `--no-map-gw` so the gateway no longer reaches the guest's loopback. Add a single `-T <gitea-port>` so Gitea is reachable on the Run's own loopback. Spike tests: `spikes/01-pasta`, `spikes/02-podman-compose`.

**Blocked by:** 01 (Spike: isolate a pool user's network with pasta), 02 (Spike: rootless Podman compose inside a pasta namespace), 13 (Run supervisor with Workspace pool)

**Status:** done

- [x] Two concurrent fake-Pi Runs both bind the same port successfully
- [ ] Runs reach the internet, and reach Gitea on their own loopback at the forwarded port, with `gt` and git configured for that address (git only: nixpkgs' `gt` is a USB tool, not Gitea's; `gt` login is a follow-up once it is packaged, as in ticket 14)
- [x] A Run cannot reach ports bound by another Run
- [x] A Run cannot reach Postgres, the Ferromancer backend's port, or any other guest-loopback service, whether by the gateway, the guest address or loopback
- [x] Nothing a Run binds becomes reachable from the guest
- [x] Each Run gets its own `/tmp`, `/var/tmp` and `/dev/shm`, plus private IPC (e.g. `PrivateTmp=yes` and `PrivateIPC=yes` on the unit), so no file or shared memory a Run leaves behind is visible to a later or concurrent Run
- [x] Pasta exits when the Run's unit stops, with no leftover processes
- [x] A VM test covers the above
