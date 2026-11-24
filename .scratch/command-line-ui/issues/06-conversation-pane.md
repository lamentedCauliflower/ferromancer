# 06: Conversation pane

**What to build:** Talking to an Agent happens in the same Pi-style pane as a Task Run, with its own multi-line composer.
- `chat maren` starts a Conversation, and `chat maren what broke last night?` starts one and sends the message. `chat 12` reopens one, and `chats` / `chats --agent maren` list them.
- The Agent's reply streams in as Markdown, tables included.
- An `ask_operator` question is a keyboard selector in the pane.
- Esc in the composer moves focus to the line.

Agent output can never inject markup or script into the page. This pane replaces today's chat start, Conversation list and Conversation views. Port it from the prototype's PiChat.

**Blocked by:** 05 (Task Run pane, Chat Run redirect and `run cancel`), for the shared pane and transcript items

**Status:** done

- [x] Commands:
  - `chat <name> [message…]` creates a Conversation with a chatable Agent, sends the message when one is given, and opens it.
  - `chat <id>` reopens a Conversation. A number is an id, anything else an Agent name.
  - `chat` with a non-chatable or unknown Agent gives an error line.
- [x] `chats [--agent A]` lists Conversations newest first, each with its Agent and title (or "nothing yet"), each a link.
- [x] The pane:
  - The header names the Agent, the Conversation and when it started.
  - The Operator's messages sit on a block, and the Agent's appear as Markdown.
  - Tool calls appear as in the Task Run pane.
  - A Chat Memory update is its own event, not a tool call.
  - "Working…" shows while the Agent is busy.
- [x] A live Conversation opens with its history and the saved transcript already drawn, then streams. It never opens empty. Only this Conversation's Agent light flares.
- [x] The composer:
  - It is focused on open. Enter sends, and Shift+Enter starts a new line.
  - Esc moves focus to the line, and `/` typed in the composer is text.
- [x] `ask_operator`:
  - A choice or confirm question is a selector, answered with ↑/↓ and Enter or by click. Esc leaves it unanswered.
  - A text question takes a typed answer.
  - An answered question shows what was answered.
- [x] The footer shows either "here · tokens · cost since it joined" or "away · your next message brings it back", plus the provider and model.
- [x] Markdown is rendered with `react-markdown` and `remark-gfm`, pinned exactly. Raw HTML in Agent output is not rendered, and no Agent content goes through `innerHTML`. The Task Run pane (ticket 05) switches to the same renderer.
- [x] Today's chat start, Conversation list and Conversation views are no longer used.
- [x] The browser check moves every existing chat check to the new pane:
  - each question-card kind answered, and a stream replayed after a reload
  - the Conversation list and history
  - memory events

  It adds:
  - `chat <name> <message>` creating the Conversation and sending the message
  - the composer keys
  - Agent output with `<img onerror>` and `<script>` producing no such elements
  - a GFM table rendered as a table

## Notes

- Commands (`web/src/line.js`): `chat` takes `<name|id> [message…]` (the second arg is `rest: true`: the raw remainder, and `parse` no longer reads a word that starts with `--` as a flag when the next positional is a `rest`, so `chat dev --help me` sends `--help me`). A number is an id (`go` gives `{ to, check }` as before; an id with a message is the line `chat: an id takes no message`), anything else is an Agent name and gives `{ start: { agent, message } }` (parse type `start`). `startChat` (`web/src/data.js`) POSTs `/api/conversations`, then `/messages`, and `Line.enter` opens `/chat/<id>`; a refused Conversation is `chat: <the API's reason>` (`pa is not chatable`, `no Agent named x`, paused or unhealthy), nothing opens, and a message that failed to send opens the Conversation anyway with `chat: could not send: ...` on the line. `chats [--agent A]` goes to `/chat` or `/chat?agent=A`.
- `web/src/chats.jsx` is the list (rows styled as the Task Run list's): newest first as the API gives them, Agent, title or "nothing yet", each a link; the filter is on the client, since the API has none. The old `ChatStart` (Agents with "New Conversation" buttons), `Conversation`, `QuestionCard` and `ChatItem` are deleted from `web/src/main.jsx`, with their astryx imports; `failure` moved to `data.js`, with a `post` helper. The Agent page and Chat Memory editor (ticket 07) and the Escalation header (08) are untouched.
- Pane (`web/src/pane.jsx`): `Conversation` is ported from `PiChat`; `Item` gained `question` (`Ask`) and the Chat Memory event (`.pi-memory`, "Chat Memory updated" or "not saved" then the outcome), and the Agent's text is `react-markdown` with `remark-gfm` (also in the Task Run pane). It draws the history, then the stream, or the Run's saved transcript (`GET /api/runs/<id>`, polled every 5 s for the footer) until the stream replays, so a live Conversation never opens empty. The Run is `sent ?? conversation.run`: a message POST sets `sent` and refreshes everything; the stream's end clears it and refreshes, so the finished Run's items are then the history's, not drawn twice. The prototype's code did not clear it. Only `useStream(runId)` opens a stream, so only the open Conversation's Agent's light flares (the Shell's `here`). "Working…" is a tool call without a result, or the Operator's message without a reply, while a Run is live. The footer is `<Agent> is here · 1.5k tokens · $0.012 since it joined` or `is away · your next message brings it back`, and the Agent's `provider/model` as the Task Run's.
- Composer: focused on open (`useEffect`), Enter sends, Shift+Enter is a new line, `/` is text (the line's `/` ignores a textarea), Esc focuses `.line input` and keeps the draft. A failed send puts the text back unless the Operator typed more. A choice or confirm is a selector (`Ask`): ↑/↓ (stopping at the ends), Enter or a click answer; Esc posts `{ cancelled: true }`, which the Agent is told is no answer, and shows as "→ cancelled" (the ticket's "leaves it unanswered"; the old Cancel button did the same). A text question has an input. An answered one reads `asked <title> → <answer>`, whether the stream or our POST says so; a 409 says "Already answered" and the keys then do nothing. A question takes the focus when it appears (a Conversation with one waiting opens there, not in the composer) and gives it to the composer once answered. React's `autoFocus` does nothing on a div, so it is an effect.
- Safety: no `rehype-raw`, no `dangerouslySetInnerHTML`, no `innerHTML` anywhere in `web/src`. react-markdown prints raw HTML as text and drops `javascript:` URLs. The Operator's messages and a Task Run's task prompt are plain text. CSS: the prototype's `pichat.css` Markdown, selector and composer rules in `web/src/main.css`, with a GFM table (scrolls sideways in its own block) and no `pre-wrap` on `.pi-asst`.
- Pinned: `react-markdown` 10.1.0 (2025-03-07) and `remark-gfm` 4.0.1 (2025-02-10), exact in `web/package.json`; `npm install` updated `web/package-lock.json`, and `npmDepsHash` in `nix/web.nix` is `sha256-Pmt+iV4zl60feZTnx53UwAN2HVvWhQJLW9V09WB8cws=` (from the mismatch error; its comment line too).
- Checks (`nix/tests/question-card.js`): the mock has Conversations 1 (a live Chat Run 7 whose stream replays 1.5 s late, its saved transcript only the first question), 2 and 3 (none), new ones started by `POST /api/conversations` (Agents boss and dev chatable, `pa` 422, `nobody` 404) and a message to a Conversation either starts a Chat Run or goes to its live one, whose stream then carries it. Moved to the pane: the list and history (`chats`, `chats --agent`, empty, click), the header, the block and the bare Markdown, a tool box, the memory event, the stream replayed after a load, the footer, each question kind answered (choice by keys with the ends, choice by click, confirm by click with its 409, text typed, Esc), and the Escalation count (now on `/agents/ok`, where the old header still is). New: the composer (focused, `/` is text, Shift+Enter, Esc to the line with the draft kept, Enter sends and clears, blank sends nothing, "Working…" until the tool result arrives), `chat dev`, `chat boss <message>`, `chat dev --help   me` (spacing kept), five error lines, `chat 1` and `chat 2`, a Markdown reply with a table, bold, `<img onerror>`, `<script>` and a `javascript:` link (no such elements, the HTML shown as text, `window.pwned` never set), the same HTML in a Task Run, and only the Conversation's Agent's light flaring.
- Ran: red first, `nix build .#checks.x86_64-linux.question-card` against the old web (the earlier checks passing, then timing out waiting for the Conversations in the new list). Green after: `question card: ok`, also with `--rebuild`. Not run: the Rust tiers and the VM checks (no backend change), and the full `nix flake check`.
- Not exercised: a real Chat Run (the mock stands in); a Conversation URL with no such id shows "No Conversation #N in this Ferro." (as a Run does), not covered by the check.
