# 08: Declare agents and create their Bot accounts

**What to build:** The Operator declares Agents under `agents.<name>`, with `role`, `description` and `model` required and defaults for the rest. Each Agent becomes a restricted Gitea Bot account in the org, and its access token is stored in Ferromancer's database, never in Nix.

**Blocked by:** 06 (Create the Operator account and org at bootstrap)

**Status:** ready-for-agent

- [ ] Build fails with a clear message for: duplicate or invalid Gitea usernames, an unknown Role, an undeclared provider, or a `reportsTo` naming a missing Agent
- [ ] A Ferro with zero Agents is valid
- [ ] Each declared Agent exists in Gitea as a Bot account with zero repo-creation quota (owners excepted)
- [ ] Each Agent's token is stored and works against the Gitea API
- [ ] Bootstrap is idempotent and reuses existing tokens
