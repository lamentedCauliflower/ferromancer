# 72: Gitea requires sign-in, and Agents are never adopted

**What to build:** Nothing in a Ferro's Gitea is readable without signing in. Today `REQUIRE_SIGNIN_VIEW` is unset and the org is public, so anyone on the LAN can read every repo, issue and PR anonymously, though the spec admits only the Operator. Registration is already disabled, which is Gitea's and NixOS's default. Separately, provisioning adopts any existing Gitea user whose name matches an Agent: it resets their password and mints a token, while any tokens they already had keep working. Found reviewing ticket 63.

**Blocked by:** 63 (Provisioning isolates failing Agents)

**Status:** ready-for-agent

- [ ] Anonymous requests to repos, issues, the API and the explore pages under `/gitea/` are refused or redirected to sign-in
- [ ] The org is private, and Agents and the Operator still have their access
- [ ] Provisioning marks an Agent unhealthy, with reason 'username taken by a non-Agent account', when the existing user wasn't created by Ferromancer (e.g. isn't a Bot account or has a non-`bots.invalid` email), instead of adopting it
- [ ] When Ferromancer does re-mint an Agent's token, every other token on that account is deleted
- [ ] A VM test covers anonymous refusal and the non-Agent name clash
