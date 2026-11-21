# 65: Ferromancer uses its own Gitea admin token

**What to build:** The backend talks to Gitea with a dedicated admin access token minted at bootstrap and stored in Ferromancer's database, not with the Operator's password. Today it uses Basic auth with the Operator's password. That breaks if the Operator enables two-factor auth, and it needs the password file re-applied on every boot. Found while reviewing tickets 06 and 08.

**Blocked by:** 06 (Create the Operator account and org at bootstrap)

**Status:** done

- [x] Bootstrap mints, or reuses, a named admin token for Ferromancer and hands it to the backend
- [x] The backend's runtime calls to Gitea use that token only
- [x] Enabling two-factor auth on the Operator account doesn't break provisioning
- [x] The backend service no longer needs the Operator password credential

**Done as:** the token (`ferromancer`, scopes write:admin, write:issue, write:organization, write:repository, write:user) is minted by the Gitea CLI as the gitea user and kept in `/state/ferromancer-oauth/admin-token` (0640 gitea:ferromancer), not in the database: bootstrap cannot write that database and must hand the token over before the backend works. The backend sends it as the Basic password (Gitea's tokens API refuses the `token` header) and reads the file on every request. A `two_factor` row stands in for TOTP in the VM test, since Gitea enrolls TOTP only in its web UI.
