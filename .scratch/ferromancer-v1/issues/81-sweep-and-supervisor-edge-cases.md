# 81: Sweep and supervisor edge cases

**What to build:** Two gaps found reviewing tickets 80 and 55.
- A repo with pull requests disabled (`has_pull_requests: false`) is skipped every sweep, because Gitea answers `/pulls` with 404 (ticket 80's VM test uses exactly this as its failing repo). So its issues never get Runs and the log gains a line each sweep. Treat pull requests disabled as no PRs, as ticket 53 did for empty repos, and keep ticket 80's isolation test working with another deterministic failure.
- After the supervisor aborts a turn (ticket 55's idle timeout during a pending question, and any other abort), `drive` waits for Pi to settle with no bound. A Pi that never settles holds its Workspace forever.

**Blocked by:** 80 (One bad repo never stops the sweep), 55 (ask_operator extension relayed over RPC)

**Status:** ready-for-agent

- [ ] An issue in a repo with pull requests disabled gets its Run, and no skip line is logged for that repo
- [ ] Ticket 80's isolation VM test uses another deterministic per-repo failure and still shows other repos are scheduled
- [ ] After an abort, Pi is given a bounded grace period (e.g. 30 s) to settle, then the Run's unit is stopped and the Run ends `failed` with a clear reason; a unit test or the VM test covers a Pi that ignores the abort (the fake Pi can do this)
