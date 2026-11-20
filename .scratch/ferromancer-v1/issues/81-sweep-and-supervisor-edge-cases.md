# 81: Sweep and supervisor edge cases

**What to build:** Two gaps found reviewing tickets 80 and 55.
- A repo with pull requests disabled (`has_pull_requests: false`) is skipped every sweep, because Gitea answers `/pulls` with 404 (ticket 80's VM test uses exactly this as its failing repo). So its issues never get Runs and the log gains a line each sweep. Treat pull requests disabled as no PRs, as ticket 53 did for empty repos, and keep ticket 80's isolation test working with another deterministic failure.
- After the supervisor aborts a turn (ticket 55's idle timeout during a pending question, and any other abort), `drive` waits for Pi to settle with no bound. A Pi that never settles holds its Workspace forever.

**Blocked by:** 80 (One bad repo never stops the sweep), 55 (ask_operator extension relayed over RPC)

**Status:** done

- [x] An issue in a repo with pull requests disabled gets its Run, and no skip line is logged for that repo
- [x] Ticket 80's isolation VM test uses another deterministic per-repo failure and still shows other repos are scheduled
- [x] After an abort, Pi is given a bounded grace period (e.g. 30 s) to settle, then the Run's unit is stopped and the Run ends `failed` with a clear reason; a unit test or the VM test covers a Pi that ignores the abort (the fake Pi can do this)

A repo whose org-listing JSON says `has_pull_requests: false` is read like an empty one: no pull request listing, its issues still read. Ticket 80's failing repo is now one with issues and pull requests both disabled: Gitea's `/issues` route (`mustEnableIssuesOrPulls`, routers/api/v1/api.go) answers 404 unless either unit is on, deterministically. Its issues are unreachable, so skipping the whole repo and logging is the right behaviour, and the test still shows `ok` scheduled and `late` protected. The VM test also has `nopr` (only pull requests disabled): its issue gets a Run and no `reading ferro/nopr failed` line appears.

After an abort `drive` allows `ABORT_GRACE` (30 s, a constant in `src/supervisor.rs`, no override) for Pi to settle; otherwise it returns `abort timed out`, and `launch` stops the unit and records the Run `failed` as for any other error, releasing the Claim and Workspace. The fake Pi ignores `abort` after a message starting `deaf `; the VM test sends `deaf ask text ...` and sees `failed:abort timed out` 60 s after the question, the unit gone and the home wiped. Not covered: an archived or mirror repo also 404s on `/pulls` (`CanEnablePulls`) while its `has_pull_requests` stays true, so it is still skipped with a log line each sweep.
