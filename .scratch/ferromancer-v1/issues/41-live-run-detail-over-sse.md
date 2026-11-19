# 41: Live Run detail over SSE

**What to build:** For a running Run, the detail view streams the transcript and tool calls live over SSE and switches to the finished view when the Run ends.

**Blocked by:** 40 (Run detail for finished Runs)

**Status:** ready-for-agent

- [ ] New messages and tool calls appear without reload
- [ ] Reconnecting mid-Run resumes without duplicating events
- [ ] The view finalises when the Run ends
