# 121: Gitea starts fast in the VM checks

**What to build:** Every VM check waits for `gitea.service` before it tests anything. That wait is 18–28 s with the check run alone, and 50–57 s in the full suite (all 16 VM checks with `--rebuild` at `7f02f36`, `waiting for unit gitea.service`), on top of about 21 s of VM boot. Outside a VM, the guest's own Gitea package against a throwaway Postgres answers `/api/healthz` 0.8–2 s after `gitea web` starts (Notes). So most of the wait is spent on something else in the guest's start. Candidates:

- the guest's own `preStart` addition in `nix/guest.nix`, which generates a 4096-bit RSA key for Gitea's OAuth2 JWT on every fresh VM, so in every check
- nixpkgs' Gitea `preStart`: secret generation, `gitea migrate`, hook and key regeneration
- Postgres's own start and `createDatabase`

Measure where the time goes, then cut it for the checks. Production keeps its behaviour, unless a change costs nothing there too and keeps ticket 109's guarantees. Found benchmarking the test loop (tickets 110–125).

**Blocked by:** None (can start immediately)

**Status:** done

- [x] The notes break down the `boot` check's wait for `gitea.service`, run alone with `--rebuild`, from the guest's own timestamps (`journalctl -o short-monotonic -u postgresql -u gitea`, or `systemd-analyze critical-chain gitea.service`, printed from the test script). The breakdown covers Postgres ready, each `preStart` step, and Gitea listening.
- [x] The biggest causes are cut for the checks, and each change says why it is safe. For example, the check nodes get a fixed test JWT key, so the RSA generation is skipped, or a setting changes for the checks only. At least one check still runs the real key-generation path (`nix/guest.nix`, the `systemd.services.gitea.preStart` addition), so ticket 109's fix stays tested.
- [ ] `boot` run alone (`time nix build --rebuild --no-link -L .#checks.x86_64-linux.boot`) reports `(finished: waiting for unit gitea.service, in N seconds)` before and after. Target: at most half of before. — measured and reported below, but the target is **not** met (18.0 → 16.1 s): 10 s of the wait is the VM booting and 1.5 s the driver's polling, so Gitea's start could go to zero and the wait would still be ~11.7 s.
- [x] `nix flake check` passes. Report the full suite's `waiting for unit gitea.service` range before (50–57 s) and after.

## Notes

- Breakdown of the `boot` check's wait, run alone with `--rebuild`, from the guest's own `journalctl -o short-monotonic -u postgresql -u gitea`
  (printed from a scratch worktree, never committed). The driver's wait is guest time plus ~1.5 s: `wait_for_unit` reads a unit's
  `ActiveState` once a second and each read is a console round trip.
  - **before**, `main` at 207c69c, 18.0 s: VM boot 7.9 s to `postgresql.service` (kernel 0.8 + initrd 3.4 + 3.7 userspace, of which 1.8 is
    udev/tmpfiles before the state disk is formatted, 0.2 the format, 0.2 the mount, 0.3 resolvconf); `initdb` 1.7 s; `postgresql-setup`
    (the `createDatabase` and the user) 0.3 s; then `gitea.service` 5.8 s = `gitea_setup` (copy app.ini, three `gitea generate secret`
    spawns, `replace-secret`) 1.0 s + `gitea migrate` + `admin regenerate hooks` ≈1.1 s + the guest's `openssl genpkey` RSA-4096 1.2 s +
    `gitea web` start 2.5 s (1.6 s of it Gitea's own ORM init); then 1.9 s of the driver polling.
  - `gitea migrate` is the run-to-run variance: 1.1 s in one run, 7.2 s in the next (that run's wait was 24.2 s), per-commit fsyncs against
    the state disk while the host's disk is busy. Nothing else moved by more than 1 s.
- Cuts (the check nodes only, in `nix/boot-test.nix`; production's behaviour is unchanged):
  - `services.postgresql.settings.fsync = "off"` and `initdbArgs = [ "--no-sync" ]`: a check's database dies with its VM. `migrate` drops to
    ≈0.7 s with the hooks and the variance goes with it. Safe: every check ends with the driver's clean ACPI poweroff, which writes the page
    cache out, and no check kills a VM under a running database (`boot` and `nix` shut down cleanly; the hard kill of ticket 109 is in
    `e2e-host`, which boots the real microVM with the production defaults).
  - A fixed test JWT key (`ferro-test-jwt-key`, built once) that an `mkBefore` `preStart` installs before the guest's `mkAfter` runs, so the
    guest finds a whole key and skips `openssl genpkey` (1.2 s → 0.02 s); the guard `[ -s data/jwt/private.pem ]` means a restart or reboot keeps
    the key it has. Safe: it signs throwaway tokens in throwaway VMs. `sweep` keeps `realJwtKey = true`, runs the real generation path and now
    asserts the key is a whole PKCS#8 `PRIVATE KEY` of more than 3000 bytes (a 4096-bit one, where Gitea's own unreached path makes 2048), so
    ticket 109's fix stays tested.
- `boot` alone, `time nix build --rebuild --no-link -L .#checks.x86_64-linux.boot`, `waiting for unit gitea.service`: **before 18.0 s** and
  24.2 s; **after 16.1 s** (16.0 and 17.1 s in two more runs). Not half of before, and not reachable from Gitea's start: of the 16.1 s, 10.2 s
  is the VM booting to `postgresql.service` (kernel+initrd 4.2, userspace 3.8 with `initdb` 1.8 and the setup 0.3) and 1.5 s the driver's 1 s
  poll, leaving 4.4 s of Gitea's own start (`preStart` 1.7, `gitea web` 2.7). The same check's rebooted wait is 14.7 s. The premise that most of
  the wait was Gitea's start does not hold on this machine: the wait is two thirds VM boot.
- What is left, in the order it would pay: `initdb` 1.8 s (a cluster made at build time plus a guarded `cp`), `gitea_setup`'s three `gitea
  generate secret` spawns 1.0 s (fixed secrets in the checks), `gitea web`'s 2.7 s (page-in of its binary and its 1.6 s ORM init; the spike's
  0.8 s was a warm host page cache, not a 9p store), the driver's 1 s poll (a guest-side `until systemctl is-active` would save ≈1 s in every
  check), and the VM boot itself (initrd 3.4 s; an initrd-less or store-image guest is not this ticket, and a 9p `/nix` is why process spawns
  cost 0.2–0.3 s each).
- Full suite, `nix flake check -L --keep-going`, 621 s, all 16 checks pass (`boot` was already built from the run above, so it did not re-run):
  `waiting for unit gitea.service` **20.6–59.7 s** per check (recovery 20.6, web 20.6, chat 23.5, review 38.1, chat-questions 38.6, containers
  40.1, rework-cap 40.5, runs 45.0, nix 45.6, webhook 46.0, workspaces 50.4, deprovision 52.4, caps 52.7, flow 57.0, sweep 59.7), median 45 s
  where every check was 50.6–57.4 s before. The spread is 16 VMs on 16 cores starving each other's boot, which is also why the maximum did not
  move; sweep's 1.2 s of real key generation is inside its 59.7 s.
- Spike 2026-11-22, outside any VM, on this machine: the guest's patched Gitea 28.3.0 (`.#checks.x86_64-linux.boot.nodes.ferro.config.services.gitea.package`) and the guest's Postgres 17.12.
  - Postgres: `initdb -N`, `postgres -c fsync=off` on a socket, `createdb gitea` took 0.5 s.
  - Gitea: `gitea web`, with an `app.ini` of `INSTALL_LOCK = true`, Postgres over the socket and fixed `SECRET_KEY`, `INTERNAL_TOKEN` and `JWT_SECRET`, answered `/api/healthz` after 2.05 s the first time and 0.79 s the second.
  - Setup: `gitea admin user create --admin`, `generate-access-token` and a `POST /api/v1/orgs` took 0.16 s.
- Per-check waits for `gitea.service` in that `--rebuild` run (all at once, 2 vCPUs each): 50.6–57.4 s in every check. On their own at 4 vCPUs (ticket 112's A/B), Gitea was up 18–20 s after the start; at 1 vCPU, 26–28 s.
- The `up()` helper in `nix/boot-test/prelude.py` waits for `gitea`, `nginx`, port 80, `ferromancer`, `ferromancer-bootstrap`, then every Agent healthy. If one of the later waits turns out to dominate once Gitea is fast, report it.
