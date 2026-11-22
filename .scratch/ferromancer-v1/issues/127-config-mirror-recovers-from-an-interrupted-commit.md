# 127: Config Mirror recovers from an interrupted commit

**What to build:** In a full-suite run under heavy load during ticket 122, the `sweep` check timed out waiting for a Run the backend never started. `unhealthy_ghoul()` restarts `ferromancer`, and the restart landed inside the Config Mirror's commit (`provision::mirror`'s `POST /repos/{repo}/contents`, about 1.3 s). Gitea logged `push back to repo ferro/config ... context canceled`, and after that `mirror` never converged on the half-committed repo.

This is a production bug, not a test flake:
- `mirror` runs inside `provision::run`, so its error fails the whole pass.
- The main loop retries a failed provisioning every 5 s and never goes on to the sweep (`src/main.rs`, the `if let Err(e) = provision::run(...)` branch, `continue`).

So a restart at the wrong moment leaves a Ferro that never starts another Run. Any restart can do it: a config change, an upgrade, the Operator's `systemctl restart`.

Fix both halves:
- the mirror converges from whatever state an interrupted commit leaves
- a failing mirror never stops the sweep

Found in ticket 122's full-suite runs (its notes).

**Blocked by:** 122 (Sweep scenarios against a real Gitea, without a VM)

**Status:** done

- [x] **Reproduce first, on the ticket 122 harness.** Find what state the interrupted commit leaves, and write it in the notes. For example, abort the `contents` request mid-flight (drop the future, or close the connection) and look at the branch, the tree and Gitea's log. Then write a test that puts a Config Mirror into that state and fails on today's code.
- [x] **The mirror converges.** From that state, a later pass makes the mirror match the config. The Config Mirror is regenerated from Nix on every start and Agents may only read it, so deleting and recreating it is acceptable if a repair is not simpler. The repo's protection still holds afterwards.
- [x] **A failing mirror never stops the sweep.** Like a failing Agent (`provision::run` records it as unhealthy and goes on), a mirror failure is logged and retried on a later pass, while the sweep runs as usual. Only the shared setup (Gitea down, teams) still holds the loop at provisioning. A harness test shows a mirror that keeps failing while an assigned issue still gets its Run.
- [x] Every test from 122 passes, including the new ones: `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test`. The `boot` VM check, which covers the Config Mirror, passes too.
- [x] `nix flake check` passes

## Notes

- Ticket 122's notes: `nix flake check` "17 m 11 s with the machine at ~2× the usual load (`sweep` timed out waiting for a Run the backend never swept: `unhealthy_ghoul`'s restart landed inside the Config Mirror's 1.3 s commit, `push back to repo ferro/config ... context canceled`, and `mirror` then never converged on the half-committed repo".
- `mirror` (`src/provision.rs`, `async fn mirror`) reads the branch's tree, compares each file's raw text, and posts one `contents` commit with `create`/`update`/`delete` operations, sending each file's `sha` from the tree. It runs only on a full provisioning (`retry_only` false). Until one succeeds, `provisioned` stays false, so every retry is a full provisioning that tries the mirror again.
- ADR 0004 (the sweep is the truth) is why the sweep must keep running: a Ferro that cannot sweep starts no Run at all, whatever the webhooks say.
- Caught again 2026-11-22 in the review suite for tickets 110–122, run at `ab36f72` plus one comment line in `src/main.rs`:
  - The commit was interrupted (`unable to push back to repo ferro/config from temporary repo, error: push failed: context canceled`) in `review`, `rework-cap` and `sweep`.
  - `sweep` wedged, then failed after 900 s of `wait_until_succeeds`.
  - The state it left: the branch's tree still lists `AGENTS.md`, but `GET /repos/ferro/config/raw/AGENTS.md?ref=main` answers 404. `mirror`'s `error_for_status()` on that raw read fails the whole provisioning, every 6 s, for good: `provisioning failed, retrying: HTTP status client error (404 Not Found) for url (http://127.0.0.1:3000/api/v1/repos/ferro/config/raw/AGENTS.md?ref=main)`.
  - This failed 2 of the last 3 full suites, so it comes before the other tickets.
- Reproduced on the 122 harness, and the state written down. A `POST /repos/ferro/config/contents` whose client goes away mid-commit (a reqwest client with a timeout, so the connection closes and Gitea cancels the handler) leaves, when it is aborted after the push and before its post-receive hook has run:
  - `GET /repos/ferro/config/git/trees/main?recursive=true` → 200, every file listed;
  - `GET /repos/ferro/config/raw/AGENTS.md?ref=main` → 404;
  - `GET /repos/ferro/config` → `"empty": true`, and `/branches` → 200 with an empty list;
  - Gitea's own database: `repository.is_empty = true`, `default_branch = 'main'`, no rows in `branch`.
  So the push had installed the commit and moved the ref, and killing the request killed `git push` (a local push: `git receive-pack`) with its post-receive hook, which is what syncs Gitea's record of the repo: Gitea goes on reading the repo as an empty one, and its `raw` endpoint answers an empty repo's 404 while `git/trees` serves the commit. `mirror`'s `error_for_status()` on that raw read then failed every provisioning, forever.
- Measured: an uninterrupted 15-file commit on the harness took 388 ms. Aborting at 32–227 ms left the repo untouched (no branch, `git/trees` 400); at 258–291 ms it left exactly the state above, every time; at 323 ms and later the commit completed.
- The fixes:
  - `mirror` (src/provision.rs): a `raw` read Gitea refuses is an `update` to write, not an error. The `sha` still comes from the tree, so the write is the same optimistic one as any drift; and the commit it makes repairs Gitea's record, because `ChangeRepoFiles` syncs the branches and clears `is_empty` for a repo it reads as empty.
  - `provision::run`: the Config Mirror is regenerated on every pass (after the Agents are provisioned, because its protection names them), and a failure is logged and never returned, so `full_pass` goes on to the sweep and the next pass tries again. Only the shared setup (Gitea down, the teams) still holds the loop at provisioning. Cost of the every-pass mirror: a handful of local GETs per pass (the tree, a raw read per file, protection reads); it writes only on drift.
  - Harness (src/testgitea.rs): `Ferro::start_mirror` (a Config Mirror for a test), `Ferro::restart` (a restart's first full pass), `Ferro::gitea_db` (Gitea's own database).
- Tests, both failing on the previous code: `a_half_committed_config_mirror_is_repaired` builds the state above with two statements against Gitea's database, then a pass converges it (raw 200, `empty` false) and the `**` protection still names the Operator alone; `a_failing_config_mirror_never_stops_the_sweep` archives the `config` repo (Gitea then refuses every commit with 423), a restart's pass still starts the assigned issue's Run, and the next pass recreates the file once the repo is opened again.
- Numbers: `devenv shell -- cargo test` 50 lib and 6 integration tests pass in ~6 s; the harness suite is 3 tests in ~5 s; `.#checks.x86_64-linux.cargo-test` and `.#checks.x86_64-linux.boot` pass (the boot check's script 127.7 s); `nix flake check -L --keep-going` all checks passed (longest VM check, `nix`, 402 s).
