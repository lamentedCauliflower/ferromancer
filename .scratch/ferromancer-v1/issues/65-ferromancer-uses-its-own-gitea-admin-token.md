# 65: Ferromancer uses its own Gitea admin token

**What to build:** The backend talks to Gitea with a dedicated admin access token minted at bootstrap and stored in Ferromancer's database, not with the Operator's password. Today it uses Basic auth with the Operator's password. That breaks if the Operator enables two-factor auth, and it needs the password file re-applied on every boot. Found while reviewing tickets 06 and 08.

**Blocked by:** 06 (Create the Operator account and org at bootstrap)

**Status:** ready-for-agent

- [ ] Bootstrap mints, or reuses, a named admin token for Ferromancer and hands it to the backend
- [ ] The backend's runtime calls to Gitea use that token only
- [ ] Enabling two-factor auth on the Operator account doesn't break provisioning
- [ ] The backend service no longer needs the Operator password credential
