# 43: Agent page

**What to build:** Each Agent has a page showing its Role, description, `reportsTo`, health (with the reason when unhealthy), limits, today's spend against its cap, pause state and recent Runs.

**Blocked by:** 34 (Daily cost cap pauses the Agent), 39 (Run list with filters)

**Status:** done

- [x] The API and UI show every field listed
- [x] An unhealthy Agent shows its reason
- [x] Today's spend matches the sum of today's Run costs

## Notes

- `GET /api/agents` is a list of `{name, role, description, reports_to, model, chatable, healthy, reason, paused, paused_until}`; `GET /api/agents/{name}` adds `limits: {daily_cost_cap}`, `spent_today` (USD, `supervisor::spent_today`, the cap's own query) and `runs` (the 10 newest, the Run list's query). 404 for an unknown name. `paused` is `paused_until > now()`; `paused_until` is kept after the pause lifts.
- Pages: `/agents` and `/agents/{name}` (the place for ticket 44's unpause button is marked in `web/src/main.jsx`); Run rows link to the Agent page, which links to `/?agent={name}`. The UI was checked by build only.
