# 06: Conversation pane

**What to build:** Talking to an Agent happens in the same Pi-style pane as a Task Run, with its own multi-line composer.
- `chat maren` starts a Conversation, and `chat maren what broke last night?` starts one and sends the message. `chat 12` reopens one, and `chats` / `chats --agent maren` list them.
- The Agent's reply streams in as Markdown, tables included.
- An `ask_operator` question is a keyboard selector in the pane.
- Esc in the composer moves focus to the line.

Agent output can never inject markup or script into the page. This pane replaces today's chat start, Conversation list and Conversation views. Port it from the prototype's PiChat.

**Blocked by:** 05 (Task Run pane, Chat Run redirect and `run cancel`), for the shared pane and transcript items

**Status:** ready-for-agent

- [ ] Commands:
  - `chat <name> [message…]` creates a Conversation with a chatable Agent, sends the message when one is given, and opens it.
  - `chat <id>` reopens a Conversation. A number is an id, anything else an Agent name.
  - `chat` with a non-chatable or unknown Agent gives an error line.
- [ ] `chats [--agent A]` lists Conversations newest first, each with its Agent and title (or "nothing yet"), each a link.
- [ ] The pane:
  - The header names the Agent, the Conversation and when it started.
  - The Operator's messages sit on a block, and the Agent's appear as Markdown.
  - Tool calls appear as in the Task Run pane.
  - A Chat Memory update is its own event, not a tool call.
  - "Working…" shows while the Agent is busy.
- [ ] A live Conversation opens with its history and the saved transcript already drawn, then streams. It never opens empty. Only this Conversation's Agent light flares.
- [ ] The composer:
  - It is focused on open. Enter sends, and Shift+Enter starts a new line.
  - Esc moves focus to the line, and `/` typed in the composer is text.
- [ ] `ask_operator`:
  - A choice or confirm question is a selector, answered with ↑/↓ and Enter or by click. Esc leaves it unanswered.
  - A text question takes a typed answer.
  - An answered question shows what was answered.
- [ ] The footer shows either "here · tokens · cost since it joined" or "away · your next message brings it back", plus the provider and model.
- [ ] Markdown is rendered with `react-markdown` and `remark-gfm`, pinned exactly. Raw HTML in Agent output is not rendered, and no Agent content goes through `innerHTML`. The Task Run pane (ticket 05) switches to the same renderer.
- [ ] Today's chat start, Conversation list and Conversation views are no longer used.
- [ ] The browser check moves every existing chat check to the new pane:
  - each question-card kind answered, and a stream replayed after a reload
  - the Conversation list and history
  - memory events

  It adds:
  - `chat <name> <message>` creating the Conversation and sending the message
  - the composer keys
  - Agent output with `<img onerror>` and `<script>` producing no such elements
  - a GFM table rendered as a table
