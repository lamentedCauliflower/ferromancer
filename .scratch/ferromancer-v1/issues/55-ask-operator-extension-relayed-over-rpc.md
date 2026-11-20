# 55: ask_operator extension relayed over RPC

**What to build:** A Ferromancer Pi extension gives chatting Agents an `ask_operator` tool for multiple-choice, free-text and confirmation questions. It raises an extension UI request that Ferromancer relays to the API and blocks until the Operator answers. Task Runs don't have it.

**Blocked by:** 17 (Package skills and extensions), 51 (Chatable Agents and first Chat Run over the API)

**Status:** ready-for-agent

- [ ] The question appears via the API with its options, and answering via the API returns the answer to the Agent
- [ ] The tool is absent in Task Runs
- [ ] A Chat Run that hits its idle timeout while a question is pending ends cleanly
- [ ] If the extension needs runtime npm dependencies, add `buildNpmPackage` (or `importNpmLock`) support to ticket 17's extension packaging first; today extensions with `dependencies` are refused at build time (found reviewing ticket 17)
- [ ] A Chat Run waiting on a pending question counts as mid-turn, so ticket 53's early reclaim (`end_idle_chats`) doesn't end it; only the idle timeout does, and that case ends cleanly per the criterion above. Decide whether a long-pending question should hold a Workspace while Task Runs wait, and record the decision (found reviewing ticket 53)
