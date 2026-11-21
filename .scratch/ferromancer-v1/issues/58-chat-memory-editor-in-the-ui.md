# 58: Chat Memory editor in the UI

**What to build:** The Operator can view and edit an Agent's Chat Memory in the UI.

**Blocked by:** 38 (Gitea OIDC login, admins only), 57 (Chat Memory file, memory tool and prompt injection)

**Status:** done

- [x] The editor loads the current memory and saves changes
- [x] Saved edits appear in the next Chat Run's prompt
- [x] The size cap is enforced in the editor
- [x] Each Chat Memory change (the `memory` tool from ticket 57) shows in that Conversation's transcript in the UI, and the editor shows when and in which Conversation memory last changed, so an injected or wrong note can be traced and removed (found reviewing ticket 57: memory text becomes part of every later Chat Run's system prompt)

## Notes

- API: `GET /api/agents/{name}/memory` → `{content, max_bytes, last_change}`, `PUT` with `{content}` → 204. Both behind the session (`auth::require`) and, for the PUT, the same-origin CSRF layer; 404 for an unknown Agent and 422 for one that is not chatable (no Chat Memory). The PUT goes through `memory::replace` like the tool, so the cap is the tool's: over 16384 bytes is 413 with the same message the Agent reads ("… Nothing was saved"), and the file is untouched.
- Provenance: each write also writes a sidecar `<agent>.json` (`{at: unix seconds, conversation: <id>|null, actor: <login>|null}`), so the memory file stays plain Markdown and no migration was needed. A file written before this ticket has no sidecar and the editor says "Never changed."; a half-written sidecar reads as none (best effort — the memory itself is what must not be lost). `memory::Change::tool(conversation)` in the Chat Run's reader (`supervisor::drive`), `Change::operator(login)` in the PUT.
- UI: on the Agent page, for chatable Agents, the editor (`MemoryEditor`) shows the last change (time, and a link to the Conversation, or "by the Operator (login)"), a byte counter (UTF-8 bytes, as the backend counts), and a Save disabled over the cap with the status message saying so — the over-cap refusal is proved twice, in the editor (nothing leaves the browser) and by the API.
- Transcript: a `tool_call` named `memory` renders as its own Chat Memory event (badge + the tool's outcome) in the chat page instead of an ordinary collapsed tool call, so the whole 16 KB memory is not dumped into the transcript. It comes from the same `Item`s the live stream and the session file produce, so both show it.
- Checks: `memory::tests` (read, cap, provenance, a corrupt sidecar), the `chat` VM check (GET after a tool change names its Conversation; 401/403 for the PUT; 413 over the cap with the file unchanged; 204 at exactly the cap and for the Operator's edit, which the next Conversation's prompt ends with; a later tool change records its Conversation and is in the Run's transcript), and `question-card` (load, counter, last-changed line with its Conversation, over-cap counter and Save refused with no PUT, a save PUTs the whole text and the line then names the Operator, and a memory tool call in a Conversation shows as a Chat Memory event). `web`, `chat`, `chat-questions` and `question-card` built; no migration, so `boot` was not re-run.
