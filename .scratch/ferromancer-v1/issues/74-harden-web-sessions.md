# 74: Harden web sessions

**What to build:** Tighten the Gitea login from ticket 38 before the UI gains endpoints that change state. Today a pending sign-in row lives 7 days though its cookie lasts 10 minutes, and anyone can create them anonymously by hitting `/auth/login`. CSRF protection rests only on SameSite=Lax, which doesn't cover GET. Admin status is checked only at sign-in, so a demoted Operator keeps access for 7 days. Found reviewing ticket 38.

**Blocked by:** 38 (Gitea OIDC login, admins only)

**Status:** done

- [x] Pending sign-ins expire after 10 minutes and are purged; repeated anonymous `/auth/login` calls can't grow the table without bound (e.g. cap pending rows, or keep the verifier in a signed cookie instead of the database)
- [x] Every API endpoint that changes state rejects GET and requires a same-origin `Origin` (or `Sec-Fetch-Site`) header; a unit test covers the check
- [x] A session is refused once its user is no longer a Gitea admin, checked at least hourly
- [x] Logout also offers a link to sign out of Gitea
- [x] A VM test covers pending-row expiry, a cross-origin POST refused, and a demoted admin losing access
