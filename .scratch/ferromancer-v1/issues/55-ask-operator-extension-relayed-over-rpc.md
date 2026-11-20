# 55: ask_operator extension relayed over RPC

**What to build:** A Ferromancer Pi extension gives chatting Agents an `ask_operator` tool for multiple-choice, free-text and confirmation questions. It raises an extension UI request that Ferromancer relays to the API and blocks until the Operator answers. Task Runs don't have it.

**Blocked by:** 17 (Package skills and extensions), 51 (Chatable Agents and first Chat Run over the API)

**Status:** done

- [x] The question appears via the API with its options, and answering via the API returns the answer to the Agent
- [x] The tool is absent in Task Runs
- [x] A Chat Run that hits its idle timeout while a question is pending ends cleanly
- [x] (Not needed: the extension has no dependencies, so ticket 17's packaging is unchanged.) If the extension needs runtime npm dependencies, add `buildNpmPackage` (or `importNpmLock`) support to ticket 17's extension packaging first; today extensions with `dependencies` are refused at build time (found reviewing ticket 17)
- [x] A Chat Run waiting on a pending question counts as mid-turn, so ticket 53's early reclaim (`end_idle_chats`) doesn't end it; only the idle timeout does, and that case ends cleanly per the criterion above. Decide whether a long-pending question should hold a Workspace while Task Runs wait, and record the decision (found reviewing ticket 53). **Decision:** it holds the Workspace, but for at most the idle timeout (`chatIdleSeconds`, default 15 minutes), counted from the question being raised (restarted by each answer while others are still pending). The early reclaim does not end it: that would throw away a turn the Operator may be about to answer, and the Agent's turn would be lost with no way to resume it mid-tool. A Task Run therefore waits at most one idle timeout behind it, the same bound as behind any idle Chat Run

## Notes

### Pi 1.5.2 (read, then checked against the real Pi, 2026-11-20)

- Tool: `pi.registerTool({name, label, description, promptGuidelines, parameters, execute(toolCallId, params, signal, onUpdate, ctx)})` (docs/extensions.md "pi.registerTool"). `parameters` is plain JSON Schema (docs/extensions.md "Tool parameter schemas and TypeBox"), so the extension imports nothing and has no npm dependencies.
- UI: in RPC mode `ctx.hasUI` is true and `ctx.ui.select/confirm/input` become `extension_ui_request` lines on stdout, blocking until an `extension_ui_response` with the same `id` arrives on stdin (docs/rpc-extension-ui.md; `dist/modes/rpc/rpc-mode.js` `createDialogPromise`). Real Pi's records:
  - `{"type":"extension_ui_request","id":"<uuid>","method":"select","title":"Which?","options":["a","b"]}` answered by `{"type":"extension_ui_response","id":...,"value":"b"}`;
  - `method":"confirm","title":..,"message":""` answered by `"confirmed":true|false`; `method":"input","title":..` answered by `"value":"text"`;
  - any dialog is dismissed by `"cancelled":true` (the extension sees `undefined`, or `false` for confirm). A response gets no reply, and one with an unknown `id` is ignored silently. `tool_execution_start` comes before the request and `tool_execution_end` after the answer.
  - An `AbortSignal` passed in the dialog options (the tool's own) resolves the dialog with `undefined`; an `abort` command settles the turn as `agent_settled {aborted: true}`, and stdin closing exits Pi with 0 (`rpc-mode.js` `onInputEnd`).
- Chat Runs only: `ferro-run` adds `-e <store path of nix/extensions/ask-operator>` (docs/cli.md `--extension`: a file or directory, loaded as it is) to a Chat Run's Pi command; the Agent's bundle (`settings.json` `packages`, every Run) does not carry it. Absent means not registered: a Task Run's Pi is never given the path. Chosen over a second bundle per Agent or an env var the extension checks, which would load it in Task Runs.
- Checks: `checks.x86_64-linux.ask-operator` runs the real Pi offline against a mock OpenAI-compatible model (`nix/tests/ask-operator.js`): with `-e` the model is offered `ask_operator` and each of select, confirm and input reaches the tool with the answer, a dismissal or an abort; without `-e` the model is not offered it. The VM test uses the fake Pi, which mirrors those records (`ask <kind> <question> | <option>...` as a chat message), and checks a Task Run's Pi has no `-e` and a Chat Run's has the extension path. Real Pi raising the request inside a Ferro VM Run was not run; the real Pi alone was.

### API

- `GET /api/conversations/{id}/questions` lists the pending questions of the Conversation's live Chat Run: `[{run, id, kind, title, options}]`, `kind` being `choice` (answer one of `options`), `text` or `confirm`; `id` is Pi's request id. The `questions` table (migration 0012) holds them keyed by (Run, id); one that is answered or whose Run has ended is no longer listed.
- `POST /api/conversations/{id}/questions/{qid}/answer` takes Pi's own response fields as the body: `{"value": "..."}` (a choice's option or free text), `{"confirmed": true|false}` or `{"cancelled": true}`. 204 once Pi has it; 404 no such question; 409 answered already or its Run is over; 422 an answer that does not fit the kind. Behind the session and the CSRF origin check like the rest.
- Live: the Run's `/api/runs/{run}/events` carries an `item` `{index, item: {type: "question", id, kind, title, options, answer}}`, `answer` null until answered, then the body that was posted (the same item is updated). The question and the answer are also lines of the Run's session file, so a finished Run's transcript shows them.
- Idle: the idle timeout is also the limit on a question. Pi blocked on one is mid-turn, so the early reclaim leaves it alone, but 15 minutes (30 s in the VM test) after the question was raised (restarted by an answer while another is pending) the supervisor aborts the turn, which dismisses the dialog, and the Run ends `succeeded`, exit reason `idle: a question was never answered`, its unit gone and Workspace wiped. The next message resumes the Conversation. The reclaim-leaves-it-alone half was not run in the VM test (it needs a full pool and Runnable work); it holds by construction, since only the wait after Pi settles listens for the reclaim.
