# 113: Checks read only whole lines of a live Run's file

**What to build:** The `chat` check failed in the full suite under load with `json.decoder.JSONDecodeError: Expecting ',' delimiter: line 1 column 25517`, raised in the prelude's `ask()`: it `cat`s a Chat Run's `/state/ferromancer/runs/<id>.jsonl` and parses every line while the backend is still appending to it, so the last line can be half written. A flake costs a full re-run of the suite (5–12 minutes). Twelve places in the check scripts parse a Run's file the same way. Give the prelude one reader that parses only complete lines (a final line with no newline yet is not an event yet), and make every check use it. Found benchmarking the test loop (tickets 110–120).

**Blocked by:** None (can start immediately)

**Status:** done

- [x] The prelude (`nix/boot-test/prelude.py`) has one helper that returns a Run's events from its file, skipping a trailing partial line; `ask()` and `tool_out()` use it
- [x] Every other place in `nix/boot-test/*.py` that parses a Run's `.jsonl` uses it too (at `74f8fca`: `chat.py` 1, `chat-questions.py` 2, `review.py` 4, `runs.py` 1, `sweep.py` 1, `web.py` 1; re-grep for `json.loads` next to `jsonl` or `splitlines`); none is left parsing the raw file itself
- [x] Waits that count lines of a live file (`grep -c agent_settled ...`) are checked for the same race; fix any that can count a half-written line
- [x] `chat`, `chat-questions`, `review`, `runs`, `sweep` and `web` pass; then `chat` passes 3 times in a row while the full suite runs beside it (`nix flake check` in another terminal), which is when it failed

## Notes

- At HEAD (after tickets 122–125 moved `sweep`, `review`, `rework-cap`, `caps` and `flow` to Rust, deleting those scripts) five places parsed a Run's file: `prelude.py` twice (`ask`, `tool_out`), `runs.py` once, `web.py` once, `chat-questions.py` once (`chat.py`'s only one was already the prelude's `ask`). All five now go through `run_events()`, which reads whole lines only (`cat … .split("\n")[:-1]`: a last line with no newline yet is still being written).
- Nine waits grepped a live Run's file: `agent_settled` (prelude `ask`, `chat.py`, `chat-questions.py` ×3), `issues=\[` (`runs.py`), `run/hold` (`web.py` ×3), `No space left on device` (`workspaces.py`). All now use `wait_line()`, which keeps the framework's retry and timeout but also requires the file to end with a newline, so a half-written line cannot satisfy the wait and then be dropped by the reader (a wait that greps and a read that skips partials must agree on what an event is).
- Checks: `nix build` of `chat`, `chat-questions`, `runs`, `web`, `boot`, `workspaces`, `containers`, `webhook`, `recovery` all pass.
- Load: the 7-check `--rebuild` load (`runs containers web boot webhook workspaces recovery`) ran beside three `chat` rebuilds, which passed in 99 s, 92 s and 84 s (and 97/100/99 s in an earlier identical round). `containers` and `recovery` had never been built on this machine, and `--rebuild` errors on a derivation it cannot check, so the load was pre-built once before the round that came back green.
- Not changed: `src/testgitea.rs` counts `agent_settled` substrings in the same files; it waits on a 34-byte line, but the same whole-line rule would be the tidier fix there.

## Notes

- The failure: full suite 2026-11-22 at `74f8fca` plus a comment in `src/main.rs`, `vm-test-run-ferro-chat`, traceback through `File "<string>", line 108, in ask` → `json.loads`. It passed in every earlier logged run of `chat`, so it needs load to show.
