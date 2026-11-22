# 126: Harden the Gitea test harness

**What to build:** Ticket 122's harness (`src/testgitea.rs`, `tests/fake-ferro-run.sh`) works for its one test. The review of tickets 110–122 found gaps that will bite once tickets 123–125 run many Ferros in parallel:
- a race for Gitea's port
- Run processes and temp files left behind
- a `stop` that has never run
- Task Run steps that write to the host's shared `/tmp`

Fix them before more tests build on it, plus a few small clean-ups the review asked for. Found reviewing tickets 110–122.

**Blocked by:** 122 (Sweep scenarios against a real Gitea, without a VM)

**Status:** ready-for-agent

- [ ] **Port race.** `TempGitea::start` (`src/testgitea.rs:53`) binds port 0, drops the listener, and Gitea binds the port later, so two parallel tests can get the same port. The harness must notice when Gitea could not bind, and when the Gitea that answers is not its own, and start again on a new port. For example, give each Gitea a unique `APP_NAME` and check it once it is up. Show it: a test that starts 8 Ferros at once passes 10 times in a row.
- [ ] **No processes left behind.** `Drop for Ferro` stops every Run (the helper's `stop-all`) before it removes the dir, so a test that fails or panics leaves no `fake-pi` behind. Show it: after a test that panics with a held Run, `pgrep -f "$dir"` finds nothing.
- [ ] **The fake helper** (`tests/fake-ferro-run.sh`):
  - It removes `pid-<id>` once its Run has exited, so a later `stop` cannot signal a recycled process group.
  - An unknown subcommand fails loudly (`*)` arm, exit 2).
  - It runs under `bash`, not `sh`: `set -m` makes a process group only where job control works without a tty. Use `rootHelper: ["bash", ...]`, or a bash shebang that works in the sandbox.
- [ ] **`stop` and `stop-all` are tested.** One harness test cancels a held Run (`Supervisor::cancel`) and sees it end `cancelled`, with its processes gone.
- [ ] **No shared `/tmp`.** Every Run gets a private temp dir: the helper sets `TMPDIR=$home/tmp`. `nix/boot-test/task-run.sh` uses `$TMPDIR` or `$HOME`, never `/tmp`: `mktemp` at line 44, `/tmp/c` and `/tmp/g` at lines 79–80. In the VM a Run's `/tmp` is private, so the VM checks behave the same.
- [ ] **The pusher is checked.** The ported scenario asserts that `fake-work` was pushed by the Agent (the branch's commit author or committer is `dev`), not only that the branch exists. Ticket 122 asked for "pushed `fake-work` as the Agent".
- [ ] **Clean-ups:**
  - `Config::root` (`src/provision.rs:105`) is renamed `root_helper`, since `TempGitea::root` is a URL.
  - An empty `rootHelper` is an error, not a panic on `[0]`.
  - The tests build `Config` with `serde_json::from_value`, and `load_from` goes if nothing else needs it.
  - `testgitea`'s `temp_dir` reuses `testdb`'s counter-suffixed dir instead of a copy.
  - The `GITEA_WORK_DIR`/`GITEA_CUSTOM`/`HOME` environment is set in one place for `gitea web` and the CLI.
  - `rblk`/`blk` in `task-run.sh` become one function.
- [ ] **`ponytail:` comments.** Every deliberate shortcut that stays says so, with its ceiling: `check-key` always succeeds; the 60 s healthz poll. devenv applies `nix/gitea.nix` to devenv's own nixpkgs (`devenv.nix`), so its Gitea can drift from the guest's; only the `cargo-test` check uses the guest's exact package.
- [ ] `devenv shell -- cargo test` (twice; report the warm wall time) and `nix build .#checks.x86_64-linux.cargo-test` pass; the VM checks that use `task-run.sh` (`boot`, `sweep`, `review`, `runs`, `chat-questions`) pass

## Notes

- From the review of `96fbf16..ab36f72` (2026-11-22). Standards: the port race, `pid-$id` never removed, no `*)` arm, `Drop` without `stop-all`, `/tmp` in `task-run.sh`, the empty-`rootHelper` panic, the naming and duplication. Spec: the pusher not checked, `set -m` under `sh`, `stop` never exercised, devenv's Gitea drifting from the guest's.
- `Supervisor` calls the helper's `stop` after a failed Run whose process group may already be gone (`src/supervisor.rs`, the cancel loop and the error path), which is why a stale `pid-<id>` is dangerous: under devenv the recycled pgid could be one of the developer's own processes.
