# 18: Default extension set

**What to build:** Every Agent gets a default extension set for rough parity with Claude Code: built-in MCP, todo, web search and fetch, and sub-agents. Plan mode and permission prompts are left out. Agents can opt out or add more.

**Blocked by:** 17 (Package skills and extensions)

**Status:** ready-for-agent

- [ ] A default Agent's Run has the MCP, todo, web and sub-agent tools available
- [ ] An Agent can disable a default extension in Nix
- [ ] Manual smoke test: a real model uses web fetch and a sub-agent in a Run
