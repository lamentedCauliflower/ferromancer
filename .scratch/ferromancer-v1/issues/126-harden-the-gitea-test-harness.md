# 126: Harden the Gitea test harness

**What to build:** Ticket 122's harness (`src/testgitea.rs`, `tests/fake-ferro-run.sh`) works for its one test. The review of tickets 110–122 found gaps that will bite once tickets 123–125 run many Ferros in parallel:
- a race for Gitea's port
- Run processes and temp files left behind
- a `stop` that has never run
- Task Run steps that write to the host's shared `/tmp`

Fix them before more tests build on it, plus a few small clean-ups the review asked for. Found reviewing tickets 110–122.

**Blocked by:** 122 (Sweep scenarios against a real Gitea, without a VM)

**Status:** done

- [x] **Port race.** `TempGitea::start` (`src/testgitea.rs:53`) binds port 0, drops the listener, and Gitea binds the port later, so two parallel tests can get the same port. The harness must notice when Gitea could not bind, and when the Gitea that answers is not its own, and start again on a new port. For example, give each Gitea a unique `APP_NAME` and check it once it is up. Show it: a test that starts 8 Ferros at once passes 10 times in a row.
- [x] **No processes left behind.** `Drop for Ferro` stops every Run (the helper's `stop-all`) before it removes the dir, so a test that fails or panics leaves no `fake-pi` behind. Show it: after a test that panics with a held Run, `pgrep -f "$dir"` finds nothing.
- [x] **The fake helper** (`tests/fake-ferro-run.sh`):
  - [x] It removes `pid-<id>` once its Run has exited, so a later `stop` cannot signal a recycled process group.
  - [x] An unknown subcommand fails loudly (`*)` arm, exit 2).
  - [x] It runs under `bash`, not `sh`: `set -m` makes a process group only where job control works without a tty. Use `rootHelper: ["bash", ...]`, or a bash shebang that works in the sandbox.
- [x] **`stop` and `stop-all` are tested.** One harness test cancels a held Run (`Supervisor::cancel`) and sees it end `cancelled`, with its processes gone.
- [x] **No shared `/tmp`.** Every Run gets a private temp dir: the helper sets `TMPDIR=$home/tmp`. `nix/boot-test/task-run.sh` uses `$TMPDIR` or `$HOME`, never `/tmp`: `mktemp` at line 44, `/tmp/c` and `/tmp/g` at lines 79–80. In the VM a Run's `/tmp` is private, so the VM checks behave the same.
- [x] **The pusher is checked.** The ported scenario asserts that `fake-work` was pushed by the Agent (the branch's commit author or committer is `dev`), not only that the branch exists. Ticket 122 asked for "pushed `fake-work` as the Agent".
- [x] **Clean-ups:**
  - [x] `Config::root` (`src/provision.rs:105`) is renamed `root_helper`, since `TempGitea::root` is a URL.
  - [x] An empty `rootHelper` is an error, not a panic on `[0]`.
  - [x] The tests build `Config` with `serde_json::from_value`, and `load_from` goes if nothing else needs it.
  - [x] `testgitea`'s `temp_dir` reuses `testdb`'s counter-suffixed dir instead of a copy.
  - [x] The `GITEA_WORK_DIR`/`GITEA_CUSTOM`/`HOME` environment is set in one place for `gitea web` and the CLI.
  - [x] `rblk`/`blk` in `task-run.sh` become one function.
- [x] **`ponytail:` comments.** Every deliberate shortcut that stays says so, with its ceiling: `check-key` always succeeds; the 60 s healthz poll. devenv applies `nix/gitea.nix` to devenv's own nixpkgs (`devenv.nix`), so its Gitea can drift from the guest's; only the `cargo-test` check uses the guest's exact package.
- [x] `devenv shell -- cargo test` (twice; report the warm wall time) and `nix build .#checks.x86_64-linux.cargo-test` pass; the VM checks that use `task-run.sh` (`boot`, `sweep`, `review`, `runs`, `chat-questions`) pass

## Notes

- From the review of `96fbf16..ab36f72` (2026-11-22). Standards: the port race, `pid-$id` never removed, no `*)` arm, `Drop` without `stop-all`, `/tmp` in `task-run.sh`, the empty-`rootHelper` panic, the naming and duplication. Spec: the pusher not checked, `set -m` under `sh`, `stop` never exercised, devenv's Gitea drifting from the guest's.
- `Supervisor` calls the helper's `stop` after a failed Run whose process group may already be gone (`src/supervisor.rs`, the cancel loop and the error path), which is why a stale `pid-<id>` is dangerous: under devenv the recycled pgid could be one of the developer's own processes.
- Port race, as built: each Gitea gets `APP_NAME = Ferromancer test <its temp dir>`, and `wait_up` returns once `/api/healthz` (up, migrations done) *and* a page naming that APP_NAME answer; a child that exited, or a page in another name, is an `Err`, and `start` kills it and retries on a fresh port (8 tries, then a panic). The sign-in page is the only one without the Operator's token, so its title carries the name. `eight_ferros_start_at_once_on_a_gitea_each` starts 8 Ferros concurrently (`multi_thread` runtime), asserts 8 distinct ports, gives each a repo and reads it back: **10/10 twice** (6–10 s per run; the suite it joined is 9–10 s). Forced collision (a first attempt on a fixed port, not committed): 7 of 8 lost the port, each saw `another Gitea answers on http://127.0.0.1:39001`, retried, and the test still passed in 8.4 s. Before `wait_up` returned at once on a foreign Gitea, that same run took 68.6 s: a loser waits the whole 60 s poll. One run of the first 10× batch took 68 s too (one start hit the 60 s limit and retried); not seen again in 30 runs.
- `Ferro`'s `Drop` runs the helper's `stop-all` through `Config::root_helper_blocking` (a `std::process::Command`: `Drop` cannot await). Shown two ways: `a_held_run_is_stopped_when_the_ferro_drops` drops a Ferro with a Run held and `pgrep -af <dir>` is empty, and a temporary test panicking with a held Run left nothing either (`pgrep -af <dir>` empty, the dir gone). The tests use `pgrep`, so `procps` joined the `cargo-test` check's `nativeCheckInputs` (the sandbox had none).
- `stop`: `a_cancelled_run_ends_cancelled_and_leaves_no_processes` cancels a held Run (`Supervisor::cancel`), sees `cancelled` in the database, the helper's `pid-<id>` gone, and no process naming the test's directory. `stop-all` was only ever run by `recover`; the drop test runs it with something to stop.
- The pusher: the ported scenario now asserts the `fake-work` branch's commit has `author.name` and `committer.name` = `dev` (`SEED`'s git identity), not just that the branch exists.
- `/tmp`: the helper exports `TMPDIR=$home/tmp`, `task-run.sh` uses `${TMPDIR:-$HOME}` for its `mktemp` and for the two `gt` clones, and `rblk`/`blk` are now one `blk <file> <pattern>`.
- A pre-existing race turned up while the suite grew: `a_half_committed_config_mirror_is_repaired` (ticket 127) tampered with Gitea's record of the mirror commit while Gitea's own push update for that commit could still be in flight, and under the 8-Ferro load it landed afterwards and repaired the "half-committed" state (about 1 run in 3: the API read the repo as non-empty, or `raw` answered 200). The test now waits for the branch row with `is_empty = false` before tampering; 6 + 2 clean suite runs since.
- Times: warm `cargo test` **5.35 s before** (measured at 4156a4f; ticket 122 recorded 4.7 s) → **9.8 / 10.2 s after**, 54 tests (the 8-Ferro test is 6.8 s of it, overlapped). The 10× loop alone: 6–10 s a run. `nix build .#checks.x86_64-linux.cargo-test`: 31 s, 54 passed, no-op on the second invocation. VM checks: `boot` 140 s, `chat-questions` 155 s, `review` 186 s, `sweep` 210 s, `runs` 263 s in one parallel build (green), and `rework-cap` 177 s alone, for the `rw2` awk merge the ticket's five do not play.
