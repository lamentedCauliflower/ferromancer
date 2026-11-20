# 57: Chat Memory file, memory tool and prompt injection

**What to build:** Each chatable Agent has one persistent Chat Memory file. It is appended to the system prompt at Chat Run start, and a `memory` tool lets the Agent update it, written back to the state volume. Last write wins, with a size cap of about 16 KB. Task Runs never see it.

**Blocked by:** 17 (Package skills and extensions), 51 (Chatable Agents and first Chat Run over the API)

**Status:** done

- [x] Memory written in one Conversation is present in a new Conversation's prompt
- [x] Updates beyond the size cap are rejected with a clear tool error
- [x] Task Runs have neither the memory content nor the tool

## Notes

- Storage: `/state/ferromancer/memory/<agent>.md` (`FERRO_MEMORY_DIR`, tmpfiles `d ... 0700 ferromancer`), written atomically (temp file, rename) by `src/memory.rs`. Plain Markdown, so ticket 58 only needs `read` and `replace` over it (`memory::replace` is the validated write, shared with the tool). The cap is 16384 bytes.
- Injection: `ferro-run start ... chat` passes the file, when non-empty, as the unit credential `memory` (root reads it; only the unit's pool user sees the copy). `withBundle` appends `# Chat Memory` and the content to the writable bundle copy's `APPEND_SYSTEM.md`, after the Agent's own prompt. A Task Run's unit gets no such credential.
- Write channel: the `memory` extension (`nix/extensions/memory`, passed with `-e` to Chat Runs only, next to `ask_operator`) calls `ctx.ui.editor("ferro:memory", content)`. Pi 1.5.2 emits that as an `extension_ui_request` (`method: "editor"`, `prefill`) on stdout and blocks for the `extension_ui_response`, so the backend's reader (`Record::memory_update`) validates and saves, then answers `value: "ok"` or the reason (shown as the tool error). Chosen over a write-back file (not immediate, no error for the Agent) and a read-write bind mount (a pool user could then write the file unvalidated, and it would be reachable beyond the tool). `editor` is not a question for the Operator (`Record::question` ignores it) and needs no new API. Pi ignores a signal for `editor`; the backend answers at once.
- Validation: size in bytes (over 16384 is rejected, the file untouched); UTF-8 holds because the content is a decoded JSON string (a non-UTF-8 line already stops Pi's reader, as before). Last write wins, one write at a time.
- Checks: unit test (`memory::tests`), the fake Pi's `memory <text>` message (`tests/pi_rpc.rs`), real Pi offline against a mock model (`checks.ask-operator`: tool present with `-e`, absent without, `ok` saved, error and dismissal are tool errors), and the `chat` VM check (memory seen by the next Conversation's prompt, cap, pool users cannot read it, Task Run has neither). Real Pi inside a Ferro VM Run was not run.
