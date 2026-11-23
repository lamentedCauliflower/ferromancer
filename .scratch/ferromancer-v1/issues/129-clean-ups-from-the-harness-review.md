# 129: Clean-ups from the harness review

**What to build:** The standards review of tickets 123–127 found:
- docs that ticket 127's change made wrong
- test-only code shipping in production
- a `ponytail:` comment in the wrong place
- stale comments
- `src/testgitea.rs` (now about 1,400 lines) repeating its own helpers

Fix them, without changing what any test asserts. Found reviewing tickets 123–127.

**Blocked by:** 128 (Restore coverage lost in the harness ports)

**Status:** done

- [x] **Every pass, not every start.** Ticket 127 made the Config Mirror regenerate on every pass, not only at start. So these say "every pass":
  - `GLOSSARY.md` (Config Mirror)
  - the mirror repo's description (`src/provision.rs`, "regenerated from Nix on every start")
  - `nix/boot-test/boot.py` (around 219)

  The mirror's doc comment says what a pass now does against Gitea, and that a hand edit to the mirror is reverted within one interval.
- [x] **Test-only code.** `root_helper_blocking` (`src/provision.rs`, used only by `src/testgitea.rs`) is under `#[cfg(test)]` or moves into the harness. It and `root_helper` share one body.
- [x] **The `ponytail:` comment in production** (`src/provision.rs` around 419, "always succeeds here") goes. `tests/fake-ferro-run.sh` already has the right one.
- [x] **Stale comments.** `task-run.sh:57` ("$3", now that `blk` takes file and needle) and every other comment the reviews named are fixed.
- [x] **Duplicated helpers.** `src/testgitea.rs` uses its own helpers everywhere:
  - `dev()`'s JSON, not inline copies (around 300, 400)
  - `repo()` and `issue_assigned()`, not repeated requests (around 301–305, 405–407, 1358, 1402–1404)
  - `raw()` for raw reads (around 377, 382, 413, 418)
  - one request-with-optional-body helper, not three (around 249, 1295, 1306)
  - one poll-until-deadline helper, not seven loops (around 274, 364, 1186, 1237, 1391, 1409, 1429)
  - no repeated GET (around 333)
- [x] **Names say what they do.** `lines()` and `series()` take their repo and issue instead of hard-wiring `ferro/rw2` and issue 2. `steps()` is named for the one string it returns. `contains()`, which asserts, is named as an assertion.
- [x] **Fixed secrets.** Each test Gitea gets fixed `INTERNAL_TOKEN`, `JWT_SECRET` and `SECRET_KEY` strings instead of three `gitea generate secret` spawns, as `testJwtKey` does in `nix/boot-test.nix`.
- [x] `devenv shell -- cargo test` (twice) and `nix build .#checks.x86_64-linux.cargo-test` pass, and the number of tests is unchanged. The `boot` VM check passes.

## Notes

- From the standards review of `6a2b4c4..c4a52f1` (2026-11-23). Line numbers are at `c4a52f1`. A judgement call the review left open, and not this ticket: `Vec<(i64, String, String, i64)>` (the interrupted Runs) travelling through `main`, `full_pass` and `Ferro`.
- As built: the docs say "every pass" (`GLOSSARY.md`, the mirror's description, `boot.py`'s mirror block and its tamper comment, which now says the repair needs no restart); the mirror's doc comment says each pass reads the branch's tree and each file, commits only what differs, and that so a hand edit is reverted within one interval. `root_helper_command` is the one body `root_helper` and the `#[cfg(test)]` `root_helper_blocking` share.
- The poll helper is a macro, `until!(secs, ms, async { … })`, not a function: the seven waits' async blocks borrow the harness, which an `FnMut`'s returned future cannot hold (and `impl AsyncFnMut` failed the `Send` bound of the one test that spawns its Ferro). Its last `Err` is what a failed wait prints, so the messages are the ones the loops had (`"{sql} was {got}, wanted {want}, after {secs} s"`). `gone()` became `assert_gone(what, look)` rather than a vacuous `assert_eq!`.
- One `send`/`operator` pair is the only place a request with an optional body is built; `api`, `raw` and `as_agent` wrap it. Fixed secrets: `SECRET_KEY` and `JWT_SECRET` are plain fixed strings, `INTERNAL_TOKEN` one `gitea generate secret` made (a well formed JWT), so no test spawns `gitea generate secret` three times.
- Times: warm `cargo test` **58.3 s before** → **54.9 / 57.2 s after**, 77 tests both sides (69 lib, 2 bin, 6 `pi_rpc`). `nix build .#checks.x86_64-linux.cargo-test` 1 m 37 s (no-op on the second invocation). `boot` VM check: 128 s, green (it plays both files this ticket touched: `boot.py` and `task-run.sh`).
- `web/`, `.secrets/`, `.cache/` untouched; `nix flake check` left to the reviewer's full-suite run.
