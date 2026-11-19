# 57: Chat Memory file, memory tool and prompt injection

**What to build:** Each chatable Agent has one persistent Chat Memory file. It is appended to the system prompt at Chat Run start, and a `memory` tool lets the Agent update it, written back to the state volume. Last write wins, with a size cap of about 16 KB. Task Runs never see it.

**Blocked by:** 17 (Package skills and extensions), 51 (Chatable Agents and first Chat Run over the API)

**Status:** ready-for-agent

- [ ] Memory written in one Conversation is present in a new Conversation's prompt
- [ ] Updates beyond the size cap are rejected with a clear tool error
- [ ] Task Runs have neither the memory content nor the tool
