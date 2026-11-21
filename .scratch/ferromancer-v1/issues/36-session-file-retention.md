# 36: Session file retention

**What to build:** Run session files older than the retention period (30 days by default, configurable) are deleted on a schedule. Run rows are kept forever.

**Blocked by:** 13 (Run supervisor with Workspace pool)

**Status:** done

- [x] Session files older than the retention period are removed, and newer ones remain
- [x] The Run row stays, and the UI-facing data reports the transcript as expired
- [x] The retention period is configurable in Nix

## Notes

- Option `services.ferromancer.runRetentionDays` (the spec's name; positive integer, default 30), passed to the backend in its config JSON.
- Schedule: a task in the backend (`runs::expire`), at start and then hourly; `POST /retention` on the ctl socket runs it now (the `web` check uses it). No systemd timer: the backend already has the pool and the runs directory.
- Selection: Runs with `ended_at` older than the period and a recorded `session_file`; the file is removed (a missing one counts) and the path set to null so later passes skip the Run. A live Run has no `ended_at`, so its file is never touched. Rows are kept forever.
- Conversations are not covered: the spec (story 90, `runRetentionDays`) is about Run transcripts. Each Run, Chat Run included, has its own `runs/<id>.jsonl`, which expires like any other; a Conversation's Pi session (`conversations/<id>/session.jsonl`) is its resume state and, like Chat Memory, never expires.
- API: `GET /api/runs/{id}` keeps `transcript_expired` and adds `retention_days`; the Run page shows "Transcript expired after N days". The SSE of an expired Run sends only `end`, no error (the page never opens SSE for a finished Run).
- Checks: `runs::tests::expire_removes_the_files_of_runs_ended_before_the_period` (boundary a minute either side), the `web` VM check (backdated Runs, ctl trigger, file gone/kept, API, SSE) and `question-card` (mocked expired Run).
