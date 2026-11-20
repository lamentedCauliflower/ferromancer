# 95: Sub-agent spend counts toward the cap

**What to build:** Ticket 18 gives every Agent a `subagent` tool (`@ravshansbox/pi-subagent`), which runs child Pi sessions on the parent's model. Their token usage never appears on the parent Run's RPC stream, so the Run's recorded cost and the daily cost cap (ticket 34) miss it: an Agent can spend without limit through sub-agents. Found reviewing ticket 18.

**Blocked by:** 18 (Default extension set)

**Status:** done

- [x] A sub-agent's usage is added to its parent Run's recorded tokens and cost (e.g. the extension reports child usage in its tool result details or a custom record the backend reads, or the child runs in RPC mode and the extension forwards usage)
- [x] The daily cost cap counts it: a VM or real-Pi test where only sub-agent spend crosses the cap pauses the Agent
- [x] If usage can't be captured reliably, the subagent extension is off by default and the ticket says why (not applicable: usage is captured once background mode is patched out, see Notes)
- [x] Fix the `nix` check race seen in ticket 94: the wait for the devenv-shell Run (`ls in-shell || ! state = running`, around `nix.py` line 171) is satisfied while that Run is still queued, so the GC step can start before the shell exists; wait on the Run actually being in its shell (found reviewing ticket 94)

## Notes

- **Where child usage comes from.** `@ravshansbox/pi-subagent@2.13.0` runs each child as `pi --mode json -p --no-session` and keeps every child message in its tool result: `result.details.results[].messages` (assistant messages with the same `usage` Pi reports, `cost.total` included, and `toolResult` messages). A child's own `subagent` call (depth cap 2) is a `toolResult` message with `toolName: "subagent"` and its own `details`. `Record::subagent_usage` (src/pi.rs) walks that on `tool_execution_end` for tool `subagent`, adds `totalTokens` and `cost.total` of every assistant message, and the supervisor adds the sum to the Run's tokens and cost like a `message_end`'s usage, so the daily cap sees it. A failed call counts too.
- **Validation.** Each message's usage is skipped unless tokens are 0..=100M (`u64` refuses negatives) and cost is finite and 0..=1000 USD; the walk stops below depth 4.
- **The patch.** Its `background` mode returns at once with `details.results = []` and delivers the child's text later as a custom message with no usage, so that spend was invisible. `nix/pi-subagent-no-background.patch` (applied in `nix/bundle.nix`, `patch` fails if the pin moves) removes `background` from the schema and always runs the call to completion. Nothing else is patched.
- **Known gaps.** A call aborted with its parent throws before returning, so the child's spend up to then is lost (the Run is ending anyway). The cap is checked when a `subagent` call ends, not while its children run: a long call overshoots, bounded by the Run timeout and cgroup (a `tool_execution_update` carries the cumulative partial `details`, should live enforcement be wanted).
- **Tests.** `default-extensions` has real Pi delegate to a sub-agent that delegates again against a mock model with costs (`background: true` asked, ignored) and asserts the nested usage (3 messages, 45 tokens, 0.03 USD); its output is the real record, copied to `tests/fixtures/subagent-tool-execution-end.json` (system messages emptied), which `src/pi.rs`'s unit tests read, and which the fake Pi replays for a Run with the prompt `subagent`. The `web` check's `spender` Agent (cap 0.005, its own message 0.001, children 0.03) is paused with `cost cap` and the Run holds 60 tokens and 0.031 USD.
- **`nix` check race.** The wait is now for the `in-shell` marker or `ended_at is not null`; a queued Run is neither.
