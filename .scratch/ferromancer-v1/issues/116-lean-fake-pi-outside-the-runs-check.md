# 116: Lean fake Pi outside the runs check

**What to build:** Every VM check but `flow`, `containers`, `workspaces` and `nix` plays the same fake Pi script (`script net` in `nix/boot-test.nix`), and every Run of it probes things only the `runs` check reads: a `sleep 3` "so Runs stay observable as running", two `python -m http.server`s and a curl loop until they answer, the network, `/tmp` and IPC leftovers, the Agent's bundle and key. A Run takes 6.5–13 s of wall time for about 1 s of CPU, and checks that chain Runs (Review, Rework, Review, …) pay it for each one: `rework-cap` has 14 Runs, `review` a dozen. Give `runs` the full probing script and every other check a lean one that keeps only what that check reads, so a Run takes a couple of seconds.

**Blocked by:** 115 (Remaining sweep sleeps use sweeps(n))

**Status:** ready-for-agent

- [ ] `runs` plays the script as it is today (all its probes); its assertions are untouched and it passes
- [ ] The other checks that played the default script play a lean one: the Task Run's own work (`taskRun`, unchanged) and the wait while `/run/hold` exists, plus any probe another check reads (at `74f8fca` only `chat.py:150`, which reads a Task Run's bundle step, `dir=` and the `APPEND_SYSTEM.md` it prints, to show a Task Run gets no Chat Memory; `runs.py:112` reads `taskRun`'s own `gt-done` lines. Re-check every `tool_out(` and every read of a Workspace's home before dropping a step: a plain grep for `mine`, `key=` or `dir=` also matches unrelated lines in `boot.py`, `deprovision.py`, `sweep.py` and `webhook.py`)
- [ ] No check relies on a Run lasting a few seconds by itself: every assertion about what happens or does not happen while a Run is live holds that Run with `/run/hold`; list each such place you changed in this ticket's notes
- [ ] In `review`, the Runs' wall times (systemd's `ferro-run-N.service: Consumed ... over Xs wall clock time` lines) are mostly under 4 s (baseline 6.5–13 s)
- [ ] Every VM check that played the default script passes, each twice with `--rebuild`; report the test script time of `review`, `rework-cap`, `sweep` and `web` before and after

## Notes

- Per-Run baseline: `review` at 1 vCPU, 2026-11-22: `ferro-run-5` 8.98 s wall / 1.19 s CPU, `-7` 6.55 / 1.11, `-8` 9.16 / 1.13, `-9` 8.75 / 1.24, `-10` 6.52 / 1.10, `-11` 8.35 / 1.03, `-12` 13.28 / 1.20.
- Blocked by 115 because both tickets edit the same sleeps and waits in the same scripts, and because the audit of "a Run must be live here" is easier once every sweep wait is an explicit `sweeps(n)`.
- The script is a list of `{ bash = ...; }` steps, one tool call each; the lean script is the same shape with fewer steps. `script net` takes the `net` flag only for the `runs` probes (`internet=`), so it may become the `runs`-only script.
