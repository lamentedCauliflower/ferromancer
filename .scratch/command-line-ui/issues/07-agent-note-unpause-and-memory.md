# 07: Agent note, `agent unpause` and `memory`

**What to build:** `agent tomas` shows everything about an Agent beside the tree: its description, Title and Role, model, manager, spend today against its cap, timeout, how many Runs it may have at once, when it was last unpaused and by whom, its Task Runs and its Conversations. `agent unpause tomas` asks `[y/N]` on the line before it lets a paused Agent spend again. `memory maren` opens the note with the Chat Memory editor focused. The note replaces today's Agent page.

**Blocked by:** 05 (Task Run pane, Chat Run redirect and `run cancel`), for the line's `[y/N]` confirmation

**Status:** ready-for-agent

- [ ] The note shows:
  - description, Title-or-Role, model, manager (or "you"), spend today and cap, timeout and concurrency
  - the last unpause (who, when)
  - when paused, until when, with the unpause control
  - when unhealthy, the reason
  - its Task Runs, each a link
  - for a chatable Agent, its Conversations, each a link

  An unknown name gives an error line.
- [ ] `agent unpause <name>`:
  - It shows `unpause <name>? It may spend up to its daily cost cap again from now. [y/N]`, and only `y` then Enter POSTs the unpause.
  - An Agent that is not paused gives an error line and asks nothing.
- [ ] The note's unpause control puts the same question on the line.
- [ ] `memory <name>` opens the Agent's note, scrolled to and focused on its Chat Memory editor. A non-chatable Agent gives an error line.
- [ ] The editor shows:
  - its byte size against the cap
  - when and in which Conversation it last changed (a link), or that the Operator changed it, or that it never changed
  - "not saved yet" while edited

  Save PUTs the whole text and is refused over the cap, saying so.
- [ ] Today's Agent page is no longer used.
- [ ] The browser check moves the existing Agent checks (unpause declined and confirmed, the last unpause shown, the Chat Memory editor's counter, last change, save and over-cap refusal) to the note and the line. It adds `memory <name>` focus and the not-paused and non-chatable error lines.
