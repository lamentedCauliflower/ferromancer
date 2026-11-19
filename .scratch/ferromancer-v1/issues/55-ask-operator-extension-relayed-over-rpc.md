# 55: ask_operator extension relayed over RPC

**What to build:** A Ferromancer Pi extension gives chatting Agents an `ask_operator` tool for multiple-choice, free-text and confirmation questions. It raises an extension UI request that Ferromancer relays to the API and blocks until the Operator answers. Task Runs don't have it.

**Blocked by:** 17 (Package skills and extensions), 51 (Chatable Agents and first Chat Run over the API)

**Status:** ready-for-agent

- [ ] The question appears via the API with its options, and answering via the API returns the answer to the Agent
- [ ] The tool is absent in Task Runs
- [ ] A Chat Run that hits its idle timeout while a question is pending ends cleanly
