# 102: Run the microVM without root

**What to build:** Ticket 59 booted the real `declaredRunner` without root only from a scratch flake: forwards bound to 127.0.0.1, its own secrets dir as the virtiofs source, and virtiofsd started by hand, because microvm.nix's `virtiofsd-run` runs supervisord as `user=root` with `--socket-group=kvm`. An Operator trying Ferromancer (or a developer reproducing a real-VM bug) has no supported way to do this. Found reviewing ticket 59.

**Blocked by:** 59 (Manual real-model smoke test of the full flow)

**Status:** done

- [x] A documented, supported way (a flake app or `nix run .#dev-vm`) boots a real Ferro as an ordinary user with `/dev/kvm` access: user-mode networking with localhost forwards, a user-owned secrets dir, virtiofsd started without root, volumes in a given directory
- [x] Secrets are never copied into the Nix store (an eval assertion or the app takes paths as runtime arguments)
- [x] The README shows the command, and a check builds the app

## Notes

- `nix run .#dev-vm -- --dir DIR --secrets DIR` (`apps.dev-vm`, `packages.dev-vm`): `nix/dev-vm-host.nix` is the host config it builds (`port = 8080`, since 80 needs root; `microvm.forwardPorts` forced to `127.0.0.1:8080`; `services.getty.autologinUser = "root"`, so the app's terminal is a usable serial console), `nix/dev-vm.nix` the script.
- Secrets are runtime-only. The host config names two files under a placeholder `secretsDir = "/secrets"` (a string, never read); the guest therefore declares `/run/host-secrets/op` and `/run/host-secrets/anthropic`, and the app hands the real `--secrets` directory to virtiofsd at run time. Nothing of that directory's path or contents is in the store (`ferromancer-bootstrap.service` carries `operator-password:/run/host-secrets/op`). The whole directory is shared read-only (a dev dir is the Operator's own); a missing file only leaves its provider unhealthy.
- virtiofsd without root: the app starts it itself (`--cache=auto --posix-acl --xattr --readonly --sandbox none`, socket `ferro-virtiofs-secrets.sock`) instead of microvm.nix's `virtiofsd-run`, whose supervisord is `user=root` and whose socket gets `--socket-group=kvm`. The socket name and the three volume image names (`state.img`, `workspaces.img`, `nix-store-*.img`) are relative in the runner, so it runs with cwd `--dir`: images are created sparse there, and stale qemu/virtiofsd sockets are removed first (one Ferro per directory). A trap kills virtiofsd on any exit; Ctrl-C (SIGINT to the process group) ends qemu, whose exit is the app's.
- Verified 2026-11-21 as an unprivileged user with `/dev/kvm`: Gitea `200` at `/gitea/`, `/api/agents` `401` (the backend answers), the UI `303` to sign-in; only `127.0.0.1:8080` listens; in the guest `findmnt /state/workspaces` shows `/dev/vdc ext4` (its own volume; `/state` is `vdb`, `/nix/.rw-store` `vdd`), `/run/host-secrets` holds exactly `op` and `anthropic` and is read-only, and `ferromancer`, `ferromancer-bootstrap`, `gitea` and `postgresql` are active (so the Operator password from the runtime directory was used). After Ctrl-C no qemu or virtiofsd process remained.
- The check is the app itself (`checks.dev-vm = packages.dev-vm`): it builds the app and, through its references, the dev runner (kernel, qemu, store disk); booting needs KVM and real time, so it is not booted in the check.
- The dev Ferro declares the `anthropic` provider and no Agents, so it boots (and Gitea/Postgres/the UI work) without a key; add Agents in `nix/dev-vm-host.nix` for real Runs. Not exercised here: an actual Run, and the Nix store overlay beyond it being mounted (`mount` showed `/nix/.rw-store` on `/dev/vdd`); ticket 103 covers the guest Nix database.
