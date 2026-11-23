# 122: Sweep scenarios against a real Gitea, without a VM

**What to build:** Only the VM checks test the scheduler, review, rework and cap logic: `nix/boot-test/` has 2,554 lines of Python, against 55 Rust tests. So a change to `src/scheduler.rs` takes a 3–6 minute VM run before you know if it works. About 75 s of that is VM boot and Gitea start. Most of the rest is the checks waiting on the clock, for sweeps (`FERRO_SWEEP_SECS=2`) and for Runs.

Outside a VM, the guest's Gitea against a throwaway Postgres starts in under 3 s (ticket 121's notes). Build a test harness beside `src/testdb.rs` that runs the backend's real code, in-process, against a real Gitea:

- A test sets up Gitea state over the API.
- It calls the main loop's full pass directly (provisioning, protection, sweep) instead of waiting for a timer.
- It awaits the Runs that pass starts. Those Runs play `fake-pi` as the current user in a temp Workspace, not through `sudo -n ferro-run`.

To prove the harness, port the first scenario of the `sweep` check to it. Tickets 123–125 port the rest of the logic checks and delete what moves. Found benchmarking the test loop (tickets 110–125).

**Blocked by:** None (can start immediately)

**Status:** done

- [x] `src/testgitea.rs` is `#[cfg(test)]`, like `testdb`. It runs a throwaway Gitea with these properties:
  - The package is the guest's patched one (`nix/guest.nix`, `services.gitea.package`). Define the override once (e.g. `nix/gitea.nix`) and use it in both places.
  - It listens on a free loopback port.
  - Its database is a second database on the test's own throwaway Postgres server.
  - It has the guest's `services.gitea.settings` that change what the API does: `REQUIRE_SIGNIN_VIEW`, the `db` issue indexer, `DISABLE_REGULAR_ORG_CREATION`, `ALLOW_FORK_WITHOUT_MAXIMUM_LIMIT`, `receive.hideRefs`.
  - It has an Operator admin, the Operator's token in a file, and the org.
  - It is stopped and removed on drop, like `TempPg`.
- [x] Tests run in parallel in one process, each with its own Gitea and Postgres. So nothing a test must vary is read from the process environment: today's env lookups (`FERRO_GITEA_API`, `FERRO_GITEA_TOKEN_FILE` in `provision::gitea`) keep working in production, but a test can set them per test (e.g. optional `Config` fields that fall back to the env, so `nix/` need not change).
- [x] The main loop's full pass is one function that `main` and the tests both call: provisioning, then the interrupted-Runs announcement, then protection, then the sweep (`src/main.rs`, the `tokio::spawn` with `let full = ...`). So the tests cannot drift from the loop's order. `main` behaves as before: same interval, a wake-up runs only the sweep, a failed provisioning retries after 5 s.
- [x] The root helper is a setting, with today's command as its default: `sudo -n ferro-run`, used for `start`, `stop` and `stop-all` in `src/supervisor.rs`, and for `check-key` in `provision::runtime_check`. Nothing in `nix/` changes. The tests pass a fake helper, a small script in `tests/`:
  - `start` runs the command after `--` as the current user, in a fresh directory per Run under the test's temp dir, with `HOME` set there and stdin passed through, so the seed script (`SEED`) reads the token.
  - It runs `sh` in place of the absolute `/run/current-system/sw/bin/sh`.
  - `stop <id>` kills that Run's process group, `stop-all` stops every Run, and `check-key` succeeds.
- [x] The fake Pi's Task Run steps live in one file that the VM checks and the tests both use (for example, move `taskRun` and `review` from `nix/boot-test.nix` into `nix/boot-test/task-run.sh`), not in two copies. The VM-only probes of `script` (other Workspaces, ports, `/tmp`, IPC, the bundle) stay in the VM checks.
- [x] One test ports the first scenario of `nix/boot-test/sweep.py` (lines 7–31), and its own time is reported (target: under 10 s):
  - An assigned issue blocked by an open issue starts no Run over three passes.
  - Once the blocker is closed, one Run starts, holds its Claim while running, succeeds and releases the Claim. No second Run starts over two more passes.
  - The Run cloned the repo (no token in the remote URL) and pushed `fake-work` as the Agent.
  - The issue has the Agent's `Run started: [run N](<ui>/runs/N)` comment, with an absolute link, and the fake Pi's own comment, and nothing else from it.
  - The Agent's token is not in the session file.
  - The VM check stays as it is: ticket 123 deletes what moves.
- [x] Gitea is provided to the tests (devenv `packages`, and the `cargo-test` check's inputs in `nix/package.nix`). `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass. Report the warm `cargo test` wall time before (4.4 s, ticket 110) and after.
- [x] `nix flake check` passes

## Notes

- Spike 2026-11-22 (ticket 121's notes): Postgres in 0.5 s; then `gitea web` with an `app.ini` of `INSTALL_LOCK = true`, `DB_TYPE = postgres` on that socket, fixed `SECRET_KEY`, and `INTERNAL_TOKEN` and `JWT_SECRET` from `gitea generate secret`; `/api/healthz` answered after 0.8–2 s. `gitea admin user create --admin --must-change-password=false ...`, `gitea admin user generate-access-token --raw --scopes all ...` and `POST /api/v1/orgs` took 0.16 s together. Set `GITEA_WORK_DIR`, `GITEA_CUSTOM` and `HOME` to the temp dir.
- A Unix socket path is limited to 107 bytes. `testdb` puts its socket in `std::env::temp_dir()`, which is short in the Nix sandbox (`/build`) and in devenv (`/tmp`). Keep the Gitea dir short too.
- `Config` is the JSON at `FERRO_CONFIG` (`provision::Config`). A test writes its own: the org, the Agents it needs (copy the shape of `nix/boot-test.nix`'s `ferromancer.agents`), `piCommand` running `fake-pi` with `FAKE_PI_SCRIPT`, a models file, and an empty `mirror` unless the test needs the Config Mirror.
- `scheduler::sweep` and `provision::run` are already plain async functions. A Run is a tokio task, so a test waits for its state by polling `runs` (for example every 50 ms, with a timeout).
- The VM checks hold Runs with `/run/hold`, which the fake Pi waits on. The harness needs its own per-test hold path, passed to the fake Pi through the script or the environment of `piCommand`.
- The scenario holds no Run open while it checks that nothing else starts. If it needs to, hold the Run rather than sleep.
- What the harness costs: `Ferro::start` (Postgres, Gitea, the Operator and the org, one full pass) plus the ported scenario is **3.3–4.1 s** in three runs (4.14, 4.02, 3.28), against the 10 s target; about 1.5 s of it is Gitea and 0.5 s Postgres.
- Warm `cargo test` wall: **4.4 s before** (ticket 110) → **4.7 s after** (4.78 and 4.71 in two runs; the Gitea test's 3.3–4.1 s runs in parallel with `testdb`'s two). In the `cargo-test` check the binary's suite is 4.25 s and the whole check 25–28 s.
- `nix/gitea.nix` carries a second, one-line `postPatch` beyond ticket 101's patch: Gitea writes a repo's hooks as `#!/usr/bin/env <SCRIPT_TYPE>`, and a Nix build sandbox has no `/usr/bin/env` (only `/bin/sh`), so the `cargo-test` check could not create a repo at all (`cannot exec 'hooks/pre-receive'`). The patch names the shell outright (`#!<SCRIPT_TYPE>`), and both sides name an absolute bash: `settings.repository.SCRIPT_TYPE = "${pkgs.bash}/bin/bash"` in `nix/guest.nix`, `command -v bash` in the tests' `app.ini`. Same interpreter, no `/usr/bin/env`.
- Moving the Task Run steps to `nix/boot-test/task-run.sh` kept their hardcoded `ferro/r2#2` (the generic tail's item) and took the host from `$GITEA_CLI_HOST` (the seed exports it: `http://127.0.0.1:3000` in the VM, the test's port outside). Generalising the repo to `$repo` broke `chat-questions`: its `r7` Run then closed `r7#2`, leaving no Runnable item, so no sweep reached `end_idle_chats` and the held Chat Run idled out at 30 s instead of being reclaimed (the `early(busy_run, 37)` bound). Headless: 144.6 s.
- `nix flake check`, three invocations: 8 m 49 s (only `chat-questions` failed, the regression above), 17 m 11 s with the machine at ~2× the usual load (`sweep` timed out waiting for a Run the backend never swept: `unhealthy_ghoul`'s restart landed inside the Config Mirror's 1.3 s commit, `push back to repo ferro/config ... context canceled`, and `mirror` then never converged on the half-committed repo; `chat` failed decoding a 20 kB JSON body cut short). `sweep` alone after that: 196 s, `chat` alone: 82 s, both green. The last `nix flake check --max-jobs 8` is green in 48 s, every check's output already in the store. Both failures are pre-existing flakiness this ticket does not touch; `sweep`'s is worth a ticket of its own (a restart during the mirror commit wedges provisioning for good).
- Review 2026-11-23: the full suite at `c4a52f1` plus a comment line in `src/main.rs` passed, all 11 VM checks green, in 537 s (`nix` 419 s, `runs` 301 s, the rest at most 189 s). That ticks the `nix flake check` criteria of 111, 112, 121, 122 and 123–125, which the first review's run could not tick (`sweep` wedged on ticket 127's bug).
