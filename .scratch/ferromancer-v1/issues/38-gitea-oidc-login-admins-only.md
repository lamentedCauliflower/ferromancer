# 38: Gitea OIDC login, admins only

**What to build:** The UI and API require login through Gitea, acting as the OAuth2/OIDC provider. Only Gitea admins (the Operator) are admitted. Bootstrap registers the OAuth2 application.

**Blocked by:** 06 (Create the Operator account and org at bootstrap), 37 (astryx SPA built by Nix and served by the binary)

**Status:** ready-for-agent

- [ ] Unauthenticated requests to the UI and API are redirected to or refused by the login
- [ ] The Operator logs in via Gitea and lands in the UI
- [ ] A non-admin Gitea account (e.g. an Agent) is refused
- [ ] The OAuth2 application is created idempotently by bootstrap
