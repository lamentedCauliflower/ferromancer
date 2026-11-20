# 84: Flow check flake under load

**What to build:** In one run of all eight VM checks built together, `flow` failed on `count(runs) == 7 and count(claims) == 0`. It passed alone and on the next full run, and it failed before the assertion had a message, so nothing shows whether it saw an 8th Run (a duplicate, which would be a real scheduler bug), a Claim not yet released, or a Run still going. Reproduce under load and find the cause. Found reviewing ticket 27.

**Blocked by:** 27 (No-progress rule)

**Status:** done

- [x] The flake is reproduced, e.g. `flow` built 10+ times alongside the other checks or with the VM's CPUs throttled, and the failure's Run and Claim rows are captured (the assertion now prints them)
- [x] The root cause is named: a test race (fix the test's wait, not by adding a sleep) or a product bug (fix it, with a unit or VM test that fails without the fix)
- [x] `flow` passes 10 consecutive times under the same load

## Notes

- Reproduced: `nix build --rebuild .#checks.x86_64-linux.flow` in a loop with 32 busy-loop processes on the 16-core host. Run 5 of 5 failed (about 90s per build under that load, 60s alone). The assertion's rows: 8 Runs, 0 Claims, the 8th a second `dev:issue:4` after `rev:review:6` had started. Not a Claim left over, and not the end-path order (mark, Run row, Claim release, Workspace release).
- Root cause, a product bug: Gitea's merge is not atomic. `POST /pulls/{n}/merge` first marks the pull request merged (and closed), and only afterwards closes the issues it references with `Closes #n`. In between, issue #4 is open and assigned to `dev`, has no open closing pull request and no Claim (the Claim on it went with `dev`'s first Run; `rev` holds the one on pull #6), so it is Runnable and a sweep starts a second Run. In the failing build the merge request took 2.6s and the sweep read #4's timeline in that gap (Gitea's request log: issue listing 77.35, #4 timeline 77.72, merge returns 78.23, "Run started" comment on #4 at 78.88, next listing without #4). Confirmed directly: a poller in the VM saw `merged:true` on pull #6 while issue #4 was still `open` (one 100ms sample in a passing build, under the same load).
- Fix: the closing-pull count (`scheduler::closing_pulls`) also counts a merged pull request, via the timeline's `ref_issue.pull_request.merged`, until the issue closes and leaves the listing. Unit test `closing_pulls_counts_open_and_merged_ones` fails without it. A VM test cannot hit the gap on demand (it is Gitea's own timing), so `flow` under load is the check. ponytail: a pull request merged into a non-default branch never closes its issue, which then stays unrunnable.
- `flow` also waited only for 7 succeeded Run rows, but the row is written before the progress mark and the Claim release, so it now waits for 7 succeeded and 0 Claims (hardening from reading the end path; not seen to fail).
- Not fixed, not seen: `sweep` reads Gitea and then the Claims. A Run that ends between the two (Claim released, Gitea read before its last writes) could in principle be started again from the stale read. Reading the Claims first would close it. No failure here came from it; a slowed-Gitea proxy that widened that window did not trigger it in two builds.
- After the fix, `flow` passed 10 builds in a row under the same 32-process load.
