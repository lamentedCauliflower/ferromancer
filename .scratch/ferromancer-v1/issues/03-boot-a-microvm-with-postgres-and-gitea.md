# 03: Boot a microVM with Postgres and Gitea

**What to build:** Enabling `services.ferromancer` on a NixOS host starts a Ferro: one qemu microVM running Postgres and Gitea, with Gitea's database in Postgres and its data on the persistent state volume. Includes the flake skeleton and a devenv for developing Ferromancer itself.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The flake exposes a NixOS module that, with only `enable = true`, builds and boots the Ferro VM
- [ ] Gitea and Postgres are running in the guest, and Gitea uses Postgres
- [ ] Postgres listens on its Unix socket only, never on TCP, so Runs can't reach it through pasta's gateway (see spike 01/02 notes)
- [ ] Gitea data and Postgres data survive a VM restart; the rest of the guest is wiped
- [ ] A NixOS VM test boots the Ferro and asserts Gitea answers HTTP inside the guest
- [ ] `devenv shell` gives a working development environment for the repo
