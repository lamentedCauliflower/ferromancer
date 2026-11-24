# 05: Task Run pane, Chat Run redirect and `run cancel`

**What to build:** `run 431` opens the Task Run in a Pi-style pane beside the fixed tree.
- The pane is read only. Where a Conversation has its composer, it says "A Task Run takes no messages".
- It streams live, and the Agent's light flares on each new step.
- A Chat Run's id, or an old `/runs/<id>` link to a Chat Run, opens its Conversation instead: a chat is only ever shown as its Conversation.
- `run cancel 431` asks on the line, shell-style, before it stops anything, and the pane's cancel control asks in the same place.

The `[y/N]` confirmation built here is the line's single way to confirm. Ticket 07 reuses it. The pane replaces today's Run detail. Port the pane from the prototype's PiChat (its read-only Task Run half and the shared transcript items).

**Blocked by:** 02 (the line over the field)

**Status:** ready-for-agent

- [ ] Each row of `GET /api/runs` and the body of `GET /api/runs/{id}` gain `conversation`: the Conversation a Chat Run serves, null for a Task Run.
- [ ] `run <id>` and `/runs/<id>` for a Chat Run replace the URL with `/chat/<conversation>`.
- [ ] The pane:
  - Its header names the Agent (with its Role, or its Title once ticket 03 lands), the Run id, and a link to the issue or pull request in Gitea, plus a `close` control.
  - The task's first prompt is labelled as the task. The Agent's messages appear as Markdown, rendered as plain text until ticket 06 brings the renderer.
  - Each tool call is a box shaded pending / ok / error, with the last 5 lines of output, expandable by click.
  - The footer shows state, duration, cost and the model. The exit reason appears once the Run ends. An expired transcript says so.
- [ ] A live Run streams over SSE, and only the open Run's Agent light flares per step. No other light opens a stream.
- [ ] `run cancel <id>`:
  - It shows `cancel Task Run <id>? Its processes stop and it cannot be resumed. [y/N]` in the output area and puts the line in a confirm state.
  - Only `y` then Enter POSTs the cancel. Anything else declines and says so.
  - A Run that is not live gives an error line and asks nothing.
- [ ] The pane's cancel control puts the same question on the line. There is no browser `confirm()`.
- [ ] Today's Run detail view is no longer used.
- [ ] Rust handler tests cover `conversation`: null for a Task Run and set for a Chat Run, in both the list and the detail. The browser check covers:
  - the pane for a live Run and for a finished one, and an expired transcript
  - the Chat Run redirect, by command and by URL
  - `run cancel`: declined by default, declined by any other answer, acted on with `y`, and refused for a finished Run
  - the cancel control asking on the line

  These replace the existing Run-page cancel checks.
