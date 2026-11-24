# 05: Task Run pane, Chat Run redirect and `run cancel`

**What to build:** `run 431` opens the Task Run in a Pi-style pane beside the fixed tree.
- The pane is read only. Where a Conversation has its composer, it says "A Task Run takes no messages".
- It streams live, and the Agent's light flares on each new step.
- A Chat Run's id, or an old `/runs/<id>` link to a Chat Run, opens its Conversation instead: a chat is only ever shown as its Conversation.
- `run cancel 431` asks on the line, shell-style, before it stops anything, and the pane's cancel control asks in the same place.

The `[y/N]` confirmation built here is the line's single way to confirm. Ticket 07 reuses it. The pane replaces today's Run detail. Port the pane from the prototype's PiChat (its read-only Task Run half and the shared transcript items).

**Blocked by:** 02 (the line over the field)

**Status:** done

- [x] Each row of `GET /api/runs` and the body of `GET /api/runs/{id}` gain `conversation`: the Conversation a Chat Run serves, null for a Task Run.
- [x] `run <id>` and `/runs/<id>` for a Chat Run replace the URL with `/chat/<conversation>`.
- [x] The pane:
  - Its header names the Agent (with its Role, or its Title once ticket 03 lands), the Run id, and a link to the issue or pull request in Gitea, plus a `close` control.
  - The task's first prompt is labelled as the task. The Agent's messages appear as Markdown, rendered as plain text until ticket 06 brings the renderer.
  - Each tool call is a box shaded pending / ok / error, with the last 5 lines of output, expandable by click.
  - The footer shows state, duration, cost and the model. The exit reason appears once the Run ends. An expired transcript says so.
- [x] A live Run streams over SSE, and only the open Run's Agent light flares per step. No other light opens a stream.
- [x] `run cancel <id>`:
  - It shows `cancel Task Run <id>? Its processes stop and it cannot be resumed. [y/N]` in the output area and puts the line in a confirm state.
  - Only `y` then Enter POSTs the cancel. Anything else declines and says so.
  - A Run that is not live gives an error line and asks nothing.
- [x] The pane's cancel control puts the same question on the line. There is no browser `confirm()`.
- [x] Today's Run detail view is no longer used.
- [x] Rust handler tests cover `conversation`: null for a Task Run and set for a Chat Run, in both the list and the detail. The browser check covers:
  - the pane for a live Run and for a finished one, and an expired transcript
  - the Chat Run redirect, by command and by URL
  - `run cancel`: declined by default, declined by any other answer, acted on with `y`, and refused for a finished Run
  - the cancel control asking on the line

  These replace the existing Run-page cancel checks.

## Notes

- API (`src/runs.rs`): `Run` (so every list row, and the detail, which flattens it) gains `conversation: Option<i64>`, selected from `runs.conversation`; null for a Task Run.
- Pane: `web/src/pane.jsx` has the prototype's `Tool` and `Item` (shared with ticket 06) and `TaskRun`, ported from `PiRun`; `pichat.css` is ported into `web/src/main.css` without the prototype's positioning (the pane fills the answer cell; under 760px it is 80vh). Agent text is plain (`white-space: pre-wrap`, a `ponytail:` note); 06 swaps in `react-markdown` and drops the `pre-wrap`. The pane has no Markdown, no `Ask` (questions) and no memory event: 06 adds those to `Item`. `OldViews` renders `TaskRun` outside the astryx `Theme`; `RunDetail` and `Step` are deleted. A Run the API does not know reads "No Task Run #N in this Ferro." (a 404 from `prefetch`); other load failures stay "Loading…", as `useJSON` swallows errors. `close` goes to `/` (the Task Run list), not back to a filtered list the Operator came from.
- Chat Run redirect, in two places that agree: the pane replaces the URL (`redirect` in `data.js`, `history.replaceState` plus a popstate) when its Run has a `conversation`, and opens no stream for it; the command does it before navigating, from the existence check, so there is no flash of the pane. `check` in the parser's `go` result gained `then(found)`: it may answer `{ error }` or `{ to }` or nothing, and `run` and `run cancel` use it. The line's check now reads fresh (`lookup` in `data.js`, the API and never the cache); `prefetch` (cached) stays for `needs`, the hold-the-old-view.
- Confirm state machine (for 07): its one home is `web/src/confirm.js`, a tiny external store. A `go` result `{ confirm: { question, post, done, name } }` (parse type `confirm`) or a click calls `ask(confirm)`; `Line` shows `asking.question` in the output area (so keystrokes do not clear it) and focuses itself; the next Enter calls `answer(text)`, which clears the state, returns "declined" for anything but `y`/`Y` (even a command), or POSTs `confirm.post`, calls `refresh()` and returns `done` (or `name: status text` for a failure, a 409 included). `cancelConfirm(id)` in `line.js` builds the object for both the command and the pane's cancel control. 07: add `sub: { unpause: ... }` returning `{ confirm: { question: "unpause <name>? ...[y/N]", post: ".../unpause", done, name }, check: { url, then } }`, and the Agent note's button calls `ask(...)` with the same object (it will want an `unpauseConfirm(name)` beside `cancelConfirm`). `run cancel` refuses a Run that is not live, is a Chat Run or is not there on the line, asking nothing. `help` lists a command's subcommands too.
- Refresh after a mutation: `refresh()` in `data.js` reloads every URL a mounted `useJSON` is showing (each registers its loader), so after a mutation the lights, the list and the pane update at once instead of at the next 5 s poll. `answer` calls it; so does the stream's `end`. Views that fetch by hand (the old Agent page, Chat Memory) are not in it: 07 should move them to `useJSON` when it replaces them.
- Stream hook: `useStream(runId, onEnd)` in `data.js` (null for none) returns the transcript upserted by index (reconnect-safe), closes its `EventSource` on unmount or when `runId` changes, and dispatches a window `step` event per item; `Shell` counts those (reset per view) and passes the count to the Light of the open Run's or Conversation's Agent (`here`), whose dot restarts a `flare` animation. So a Conversation (06) only calls `useStream(run)` and its Agent's light flares with no more wiring. Only the pane opens a stream; the lights never do.
- Checks: Rust `runs::tests::runs_carry_their_conversation_in_the_list_and_the_detail`. Browser (`nix/tests/question-card.js`): the old Run-page cancel checks (and their `confirm()` counting, which the Agent page's unpause checks now count from 0) are replaced by the pane section: a live Run (header, the task label, plain text, a box per state with distinct shades, last 5 lines and click to expand, footer with the model, read only with a cancel control, the Agent's light marked), the stream (one `EventSource` for the open Run only, still one after a poll of the lights, closed on leaving, none for a finished Run or a Chat Run), flares (none before a step, `dev` only after one), a finished Run, an expired transcript, an unknown Run, `close`, the Chat Run by command and by URL (URL replaced, one history entry; Run 9 turned into a Chat Run after being seen, to show the command reads fresh), `run cancel` declined by Enter alone, `n`, `yes`, another command and `ye`, acted on with `y` (the lights refreshed within 1.5 s of the POST, synced to just after a poll), refused for a finished, cancelled, unknown and Chat Run and with no id, and the pane's control asking on the line with focus there and no dialog.
- Ran: red first, the Rust test (`runs_carry...`: `conversation` absent from the JSON) and `question-card` against the old web (every earlier check passing, then the first pane assertion timing out on the old Run page). Green after: `devenv shell -- cargo test -- --skip testgitea::` (all pass) and `nix build .#checks.x86_64-linux.question-card` (`question card: ok`, also with `--rebuild`).
- Not exercised: the scenario tier and the VM checks (nothing there reads the Run list or detail's new field); the full `nix flake check`. In the test, the browser keeps an `EventSource` of a page that was replaced by `Page.navigate` open (the server never sees it close), so stream closing is checked by navigating on the line.
