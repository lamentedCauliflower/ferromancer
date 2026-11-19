# 67: Deprovision removed Agents

**What to build:** When an Agent is removed from the Nix config, its Gitea account is disabled (login prohibited) and its stored token is revoked and deleted, so it can no longer act. Its history stays in Gitea. Today a removed Agent keeps a working account and token. Found while reviewing ticket 08.

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** ready-for-agent

- [ ] After removing an Agent and restarting, its token no longer works and its row is gone
- [ ] Its account can't log in or act, but its issues, comments and commits remain attributed to it
- [ ] Re-adding the same name reactivates the account with a new token
- [ ] Gitea users that were never Ferromancer Agents are never touched
