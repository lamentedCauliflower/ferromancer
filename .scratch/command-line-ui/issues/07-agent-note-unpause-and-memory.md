# 07: Agent note, `agent unpause` and `memory`

**What to build:** `agent tomas` shows everything about an Agent beside the tree: its description, Title and Role, model, manager, spend today against its cap, timeout, how many Runs it may have at once, when it was last unpaused and by whom, its Task Runs and its Conversations. `agent unpause tomas` asks `[y/N]` on the line before it lets a paused Agent spend again. `memory maren` opens the note with the Chat Memory editor focused. The note replaces today's Agent page.

**Blocked by:** 05 (Task Run pane, Chat Run redirect and `run cancel`), for the line's `[y/N]` confirmation

**Status:** done

- [x] The note shows:
  - description, Title-or-Role, model, manager (or "you"), spend today and cap, timeout and concurrency
  - the last unpause (who, when)
  - when paused, until when, with the unpause control
  - when unhealthy, the reason
  - its Task Runs, each a link
  - for a chatable Agent, its Conversations, each a link

  An unknown name gives an error line.
- [x] `agent unpause <name>`:
  - It shows `unpause <name>? It may spend up to its daily cost cap again from now. [y/N]`, and only `y` then Enter POSTs the unpause.
  - An Agent that is not paused gives an error line and asks nothing.
- [x] The note's unpause control puts the same question on the line.
- [x] `memory <name>` opens the Agent's note, scrolled to and focused on its Chat Memory editor. A non-chatable Agent gives an error line.
- [x] The editor shows:
  - its byte size against the cap
  - when and in which Conversation it last changed (a link), or that the Operator changed it, or that it never changed
  - "not saved yet" while edited

  Save PUTs the whole text and is refused over the cap, saying so.
- [x] Today's Agent page is no longer used.
- [x] The browser check moves the existing Agent checks (unpause declined and confirmed, the last unpause shown, the Chat Memory editor's counter, last change, save and over-cap refusal) to the note and the line. It adds `memory <name>` focus and the not-paused and non-chatable error lines.

## Notes

- The note is `AgentNote` in `web/src/agent.jsx`, ported from the prototype's, with the old Agent page's behaviour kept. It reads the Agent with `useJSON` (polled every 5 s, like the lights) and the Conversations from `/api/conversations` filtered to the Agent; `agent unpause` and `memory` are in `COMMANDS` (`web/src/line.js`), whose `check` asks the API fresh, so a stale Agent list neither hides nor invents a verdict. The Task Runs are the Agent's recent ten without Chat Runs (`conversation == null`), with a last line naming `runs --agent <name>` for the rest. The old `AgentDetail`, `MemoryEditor` and the helpers only they used are gone from `web/src/main.jsx`; `AgentList` and the old header stay until their own tickets.
- `unpauseConfirm` sits beside `cancelConfirm`; the note's control calls `ask(unpauseConfirm(name))`, which focuses the line. A 409 (not paused any more) is printed as `agent unpause: 409 ...`, not hidden as before; the refresh after the POST shows how the Agent stands. There is no `window.confirm()` left in `web/`; the check now asserts no dialog opened at all.
- `memory <name>` opens `/agents/<name>?memory`, the note with `focus`, which focuses the textarea (and so scrolls to it) once the memory is in. The query is part of the view's key, so `memory x` from `agent x` focuses it, and a reload reopens it. `memory` on a non-chatable Agent is `memory: <name> is not chatable`, on an unknown one `memory: no Agent named <name>`.
- The editor: the counter in UTF-8 bytes against the cap, last change (when, and the Conversation as a link, or "by the Operator (login)", or "never changed"), "not saved yet" while the text differs from the file, `save` PUTs the whole text and is disabled over the cap (which says so) and while nothing is edited, a failed PUT is a line under it. The memory is loaded once and after a mutation (`refresh()`), not polled, so an edit in progress is never replaced.
- 06a's later-tickets item: `Shell` calls `ask(null)` when the URL changes, so a pending question never outlives the view it was asked about, and the next Enter is the Operator's new command (checked: ask on `/agents/pa`, click boss's light, `home` goes home and posts nothing). Esc stays 09's.
- `needs()` in `shell.jsx` also prefetches the Conversations for a chatable Agent, so the note does not draw them late. Not exercised: a real 413 from the API on save (the editor never sends over the cap; the line below the editor would show it).
- The check moved the Agent page's cases to the note and the line and added the rest. It also waits for the Conversation composer's focus after a click on a list row before typing (an old race: the composer's focus on mount took the first keys, seen as `hats --agent boss`). One run in five of this session failed at the 15-Agent tree's "fits its box" at the end (a zoom measured before the layout settled); it is not from this ticket, and the next four runs passed.
