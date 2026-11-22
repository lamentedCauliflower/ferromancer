# 113: Checks read only whole lines of a live Run's file

**What to build:** The `chat` check failed in the full suite under load with `json.decoder.JSONDecodeError: Expecting ',' delimiter: line 1 column 25517`, raised in the prelude's `ask()`: it `cat`s a Chat Run's `/state/ferromancer/runs/<id>.jsonl` and parses every line while the backend is still appending to it, so the last line can be half written. A flake costs a full re-run of the suite (5–12 minutes). Twelve places in the check scripts parse a Run's file the same way. Give the prelude one reader that parses only complete lines (a final line with no newline yet is not an event yet), and make every check use it. Found benchmarking the test loop (tickets 110–120).

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The prelude (`nix/boot-test/prelude.py`) has one helper that returns a Run's events from its file, skipping a trailing partial line; `ask()` and `tool_out()` use it
- [ ] Every other place in `nix/boot-test/*.py` that parses a Run's `.jsonl` uses it too (at `74f8fca`: `chat.py` 1, `chat-questions.py` 2, `review.py` 4, `runs.py` 1, `sweep.py` 1, `web.py` 1; re-grep for `json.loads` next to `jsonl` or `splitlines`); none is left parsing the raw file itself
- [ ] Waits that count lines of a live file (`grep -c agent_settled ...`) are checked for the same race; fix any that can count a half-written line
- [ ] `chat`, `chat-questions`, `review`, `runs`, `sweep` and `web` pass; then `chat` passes 3 times in a row while the full suite runs beside it (`nix flake check` in another terminal), which is when it failed

## Notes

- The failure: full suite 2026-11-22 at `74f8fca` plus a comment in `src/main.rs`, `vm-test-run-ferro-chat`, traceback through `File "<string>", line 108, in ask` → `json.loads`. It passed in every earlier logged run of `chat`, so it needs load to show.
