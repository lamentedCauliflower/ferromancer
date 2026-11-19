# 62: Agents are true Gitea Bot accounts

**What to build:** Each Agent's Gitea account is of type Bot, with no password, as the spec says (Q15). Today Agents are ordinary users given a random password, which Ferromancer uses to mint their token. The Gitea source (v28) shows the admin API accepts `type: "Bot"` and refuses a password for Bot accounts. It also shows `POST /users/{name}/tokens` accepts a site admin's credentials for another user, so tokens can be minted without any Agent password. Found while reviewing ticket 08.

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** done

- [x] Every Agent account has type Bot and no usable password
- [x] Agent tokens are minted with admin credentials, with no Agent password involved at any point
- [x] Existing non-Bot Agent accounts are converted on the next start (only accounts carrying ticket 72's `<name>@bots.invalid` marker; any other clash stays unhealthy)
- [ ] ~~Bot type plus the email becomes provisioning's ownership marker, replacing the email-only check from ticket 72~~ Superseded: this contradicts the criterion above, which converts non-Bot accounts that carry the email. The email stays the marker, and Bot type is the result of provisioning
- [x] Token reuse and idempotency from ticket 08 still hold: a restart creates no new tokens
- [x] The boot VM test asserts the Bot type and that password login as an Agent fails
