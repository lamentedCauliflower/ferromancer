# 64: Host-to-Ferro end-to-end test

**What to build:** A test that boots the real microVM from a host config built with the `services.ferromancer` module, and reaches it from the host. The existing boot test runs the guest config in an ordinary test VM. That leaves qemu port forwarding, the virtiofs secrets share and the host module untested at runtime: tickets 04 and 05 claim reachability from the host, but nothing exercises it. Found while reviewing tickets 03–07.

**Blocked by:** 04 (Serve Gitea at /gitea/ and reach it from the host), 05 (Backend serves / with database migrations), 07 (Secrets share into the guest), 73 (Runs cannot reach the host or the guest from inside)

**Status:** done

- [x] A NixOS test (nested virtualisation) or a documented manual script boots the host config and the Ferro microVM
- [x] From the host: `/` shows the backend, `/gitea/` serves Gitea, and a clone and push through the forwarded port work
- [x] The guest reads a secret that came through the host share
- [x] State survives a host-side restart of the microVM unit
- [x] If nested virtualisation isn't available in CI, the manual script's last successful run is recorded in the ticket

## Notes

- `nix/e2e-host.sh`, exposed as `nix run .#e2e-host` (`apps.e2e-host`, `packages.e2e-host`): a script, not a nested NixOS test. It boots `devVmFor { }` (the real `nixosModules.default` host config, real qemu user-mode forwarding on `127.0.0.1:8080`, real virtiofsd serving the secrets dir) against a 0700 `mktemp -d`, holding only a dummy `op` password (no provider key). It checks from the host: `/` answers 303 to `/auth/login` (the backend, not nginx's default or Gitea), the Operator signs in over `/gitea/api/v1/version` and `/api/v1/user`, a repo is created and cloned through the forwarded port, a commit is pushed to `main` and read back from `/api/v1/repos/op/e2e/git/commits/<sha>`. The sign-in *is* the secret check: `ferromancer-bootstrap` read the password from `/run/host-secrets/op`, the host share. Then it stops the VM, boots it again on the same `--dir`, and checks `git ls-remote` and a fresh clone still give the same commit and file.
- Restart, and what that leaves untested: the dev VM has no systemd unit, so the script stops the guest with the runner's own `microvm-shutdown` (ACPI power-down through QMP — what `microvm@ferro`'s `ExecStop` does) and starts the app again on the same directory. Untested: the `microvm@ferro` and `microvm-virtiofsd@ferro` units themselves (start/stop ordering, `ferromancer-secrets.service` rerun on unit restart, `AmbientCapabilities`), and `virtiofsd-run` as root — the dev app starts virtiofsd unprivileged instead. A hard kill (Ctrl-C/`kill`) is *not* a valid restart: it left Gitea's `data/jwt/private.pem` zero-length ("no valid PEM data"), so Gitea restart-looped; only the clean ACPI shutdown flushes the guest's filesystems.
- Readiness: Gitea answers nothing anonymously (`REQUIRE_SIGNIN_VIEW`, a 403 on its API), so the script waits for an authenticated version request, which also means bootstrap has created the Operator.
- Last successful run: **2026-11-21** on `main`, unprivileged with `/dev/kvm` (nested), twice: 42 s and 51 s wall time (the second from the committed tree): `e2e-host: ok (backend, Gitea, clone/push as op, the password from the share, state after a restart)`. No qemu, virtiofsd or app process and no temp dir left afterwards. Also built: `.#checks.<system>.{runner,dev-vm,dev-vm-example,dev-vm-secret-paths}`, `nix flake check --no-build` and `nix develop -c cargo test` pass.
- Not covered: a Run reaching (or not reaching) the host's loopback (ticket 73's last criterion) — this boots no Agents and starts no Run.
