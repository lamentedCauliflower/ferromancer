# 12: Fake Pi and Rust Pi RPC client

**What to build:** A typed Rust client for the subset of Pi's JSONL RPC protocol Ferromancer uses, plus a fake Pi that speaks the same protocol and replays a scripted sequence of actions (shell commands and events). The fake Pi is the test double for every later VM test.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The client sends a prompt, follow-up and abort, and receives message, tool-execution, usage and settled events
- [ ] The client treats `agent_settled` as completion
- [ ] The fake Pi runs a script of shell commands and emits matching tool and usage events
- [ ] A Rust test drives the fake Pi end to end and writes the event stream to a session file
- [ ] The client's types are pinned to the Pi version in the flake
