# 36: Session file retention

**What to build:** Run session files older than the retention period (30 days by default, configurable) are deleted on a schedule. Run rows are kept forever.

**Blocked by:** 13 (Run supervisor with Workspace pool)

**Status:** ready-for-agent

- [ ] Session files older than the retention period are removed, and newer ones remain
- [ ] The Run row stays, and the UI-facing data reports the transcript as expired
- [ ] The retention period is configurable in Nix
