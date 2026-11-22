# 121: Gitea starts fast in the VM checks

**What to build:** Every VM check waits for `gitea.service` before it tests anything. That wait is 18–28 s with the check run alone, and 50–57 s in the full suite (all 16 VM checks with `--rebuild` at `7f02f36`, `waiting for unit gitea.service`), on top of about 21 s of VM boot. Outside a VM, the guest's own Gitea package against a throwaway Postgres answers `/api/healthz` 0.8–2 s after `gitea web` starts (Notes). So most of the wait is spent on something else in the guest's start. Candidates:

- the guest's own `preStart` addition in `nix/guest.nix`, which generates a 4096-bit RSA key for Gitea's OAuth2 JWT on every fresh VM, so in every check
- nixpkgs' Gitea `preStart`: secret generation, `gitea migrate`, hook and key regeneration
- Postgres's own start and `createDatabase`

Measure where the time goes, then cut it for the checks. Production keeps its behaviour, unless a change costs nothing there too and keeps ticket 109's guarantees. Found benchmarking the test loop (tickets 110–125).

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The notes break down the `boot` check's wait for `gitea.service`, run alone with `--rebuild`, from the guest's own timestamps (`journalctl -o short-monotonic -u postgresql -u gitea`, or `systemd-analyze critical-chain gitea.service`, printed from the test script). The breakdown covers Postgres ready, each `preStart` step, and Gitea listening.
- [ ] The biggest causes are cut for the checks, and each change says why it is safe. For example, the check nodes get a fixed test JWT key, so the RSA generation is skipped, or a setting changes for the checks only. At least one check still runs the real key-generation path (`nix/guest.nix`, the `systemd.services.gitea.preStart` addition), so ticket 109's fix stays tested.
- [ ] `boot` run alone (`time nix build --rebuild --no-link -L .#checks.x86_64-linux.boot`) reports `(finished: waiting for unit gitea.service, in N seconds)` before and after. Target: at most half of before.
- [ ] `nix flake check` passes. Report the full suite's `waiting for unit gitea.service` range before (50–57 s) and after.

## Notes

- Spike 2026-11-22, outside any VM, on this machine: the guest's patched Gitea 28.3.0 (`.#checks.x86_64-linux.boot.nodes.ferro.config.services.gitea.package`) and the guest's Postgres 17.12.
  - Postgres: `initdb -N`, `postgres -c fsync=off` on a socket, `createdb gitea` took 0.5 s.
  - Gitea: `gitea web`, with an `app.ini` of `INSTALL_LOCK = true`, Postgres over the socket and fixed `SECRET_KEY`, `INTERNAL_TOKEN` and `JWT_SECRET`, answered `/api/healthz` after 2.05 s the first time and 0.79 s the second.
  - Setup: `gitea admin user create --admin`, `generate-access-token` and a `POST /api/v1/orgs` took 0.16 s.
- Per-check waits for `gitea.service` in that `--rebuild` run (all at once, 2 vCPUs each): 50.6–57.4 s in every check. On their own at 4 vCPUs (ticket 112's A/B), Gitea was up 18–20 s after the start; at 1 vCPU, 26–28 s.
- The `up()` helper in `nix/boot-test/prelude.py` waits for `gitea`, `nginx`, port 80, `ferromancer`, `ferromancer-bootstrap`, then every Agent healthy. If one of the later waits turns out to dominate once Gitea is fast, report it.
