# 51: Chatable Agents and first Chat Run over the API

**What to build:** Agents with `chat.enable` can be chatted with. The API lets the Operator create a Conversation and post a message, which starts a Chat Run that resumes the Conversation's persistent Pi session. Chat Runs have the Agent's normal tools and Gitea access.

**Blocked by:** 13 (Run supervisor with Workspace pool), 38 (Gitea OIDC login, admins only)

**Status:** ready-for-agent

- [ ] Only chatable Agents accept Conversations, and others are refused
- [ ] Posting a message returns the Agent's reply, and the session file persists on the state volume
- [ ] A second message in the same Chat Run continues the same session
- [ ] A Chat Run can act in Gitea as the Agent (e.g. an owner creating a repo)
