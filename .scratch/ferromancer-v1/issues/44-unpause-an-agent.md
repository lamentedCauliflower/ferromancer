# 44: Unpause an Agent

**What to build:** The Operator can unpause an Agent paused by its cost cap, from the Agent page, making its items Runnable again.

**Blocked by:** 43 (Agent page)

**Status:** done

- [x] Unpause clears the pause, and Runnable items start on the next sweep
- [x] The action is recorded with time and actor

## Notes

- `POST /api/agents/{name}/unpause` (`agents::unpause`), behind the session and the CSRF layer. 204 on success; 404 unknown Agent; 409 not paused (no `agents_state` row counts as not paused). It clears `paused_until` and inserts the action in one statement, then wakes the sweep (the webhook's `Notify`), so Runnable items start at once.
- Where it is recorded: new table `agent_actions` (migration 0016: agent, action, actor = the Operator's login from the session, `at`, `spent_today`), kept as history. `GET /api/agents/{name}` gains `last_unpause: {by, at}` and `cap_spent`.
- Cap rule after unpause: today's spend still counts as spend (the page's `spent_today` is unchanged, still the sum of today's Run costs), but the cap is checked against `supervisor::cap_spent` = today's spend less the `spent_today` noted at the Operator's latest unpause that UTC day. So unpause lets the Agent spend a full cap again from that moment, until new spend crosses it (then it is paused again until midnight). Without this the next usage event would re-pause it at once on the spend that paused it. Chosen over "unpaused_at, count only Runs started later" because a Run already live at the unpause would escape the cap.
- UI: an Unpause button on the Agent page while paused, behind `confirm()`; it POSTs and reloads (a 409 just reloads). The page shows "Last unpause: login, time" and, when it differs, the spend counted toward the cap.
- Tests: unit `agents::tests::unpause_counts_only_later_spend_toward_the_cap` (real Postgres); `web` (401 without a session, 403 without same-origin proof, 405 for GET, 404, 409 for an Agent not paused, nothing recorded by those; `spender`, paused by 0.031 USD against a cap of 0.005, is unpaused, its item gets a Run on the next sweep that is stopped only at the sixth message, 0.006 USD, not the first; the action row has actor `op` and time; a second unpause is recorded, a third is a 409); `question-card` drives the Agent page (no button when not paused; declining posts nothing; confirming POSTs `/api/agents/pa/unpause` and the page shows the last unpause). `boot` now expects 16 migrations.
