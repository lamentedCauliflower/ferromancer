# 54: Conversation list and history

**What to build:** The Operator sees all Conversations per chatable Agent, opens any of them with its full history, and continues it.

**Blocked by:** 52 (Streaming chat UI)

**Status:** done

- [x] Conversations are listed per Agent with title and last activity
- [x] Opening one shows the full history from its session
- [x] Continuing an old Conversation resumes it

## Notes

- API: `GET /api/conversations` (all of them, `updated_at` desc: `{id, agent, title, created_at, updated_at}`) and `GET /api/conversations/{id}` (the same, plus `run`: its live Chat Run or null, and `history`). Continuing is the existing `POST /api/conversations/{id}/messages`, which resumes the session (ticket 51).
- Migration 17 adds `title` (the first message, `left(..., 80)`, set once; null until then) and `updated_at` (moved by every message), so the list is one query rather than a read of every session file.
- `history` parses the Conversation's own Pi session file into the Run page's `runs::Item` shape (messages, tool calls with their results), so the chat page renders history and live stream with the same components. It reads Pi's session format (message entries whose content holds `toolCall` blocks, and `toolResult` entries) and the fake Pi's flatter one; the session header, usage and custom entries are skipped. No compaction or branch-tree walking: the file as written.
- While a Chat Run is live its session file belongs to the pool user (ticket 51), so `history` is empty then and the detail names the live `run` instead; the page opens that stream, which replays the Run from its start. So the page no longer finds the Run from a pending question after a reload (`/api/conversations/{id}/questions` is unchanged, unused by the UI now).
- The Conversations directory is `FERRO_CONVERSATIONS_DIR` (default `/state/ferromancer/conversations`).
- UI: the Chat page lists every Conversation (Agent, title, last activity) newest first, below the chatable Agents; `/chat/<id>` renders the history, then the live transcript. No new dependency.
- Checks: `chat` (three Conversations of one Agent, the newest first with their titles, the detail's `run`/empty history while live and the session's messages once the Runs end, and a new message to the older one resuming it — the fake Pi's command reads the earlier message out of `session.jsonl`), `question-card` (the list renders with links in order, and opening one shows the session's user message, assistant reply and tool call), and `conversations::tests` for the parser. `boot` expects 17 migrations now.
