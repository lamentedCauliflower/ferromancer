# 10: Sign-in and `logout`

**What to build:** The UI never shows a signed-out page. Opening it signed out already goes to the Gitea login: the server redirects page loads. A session that expires while the UI is open sends the browser to the Gitea login on the next request. `logout` signs the Operator out of both the Ferro and Gitea in one command. Otherwise the still-live Gitea session would sign them straight back in.

**Blocked by:** 02 (the line over the field)

**Status:** ready-for-agent

- [ ] Any 401 from the API sets the page's location to `/auth/login`.
- [ ] `logout` POSTs the Ferro logout, then navigates to Gitea's sign-out.
- [ ] Today's signed-out page and its "sign out of Gitea too" link are removed.
- [ ] A non-admin's login still ends at the server's refusal, with no redirect loop.
- [ ] The browser check covers a 401 navigating to `/auth/login`, and `logout` POSTing then navigating to Gitea's sign-out.
