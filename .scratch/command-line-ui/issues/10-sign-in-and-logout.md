# 10: Sign-in and `logout`

**What to build:** The UI never shows a signed-out page. Opening it signed out already goes to the Gitea login: the server redirects page loads. A session that expires while the UI is open sends the browser to the Gitea login on the next request. `logout` signs the Operator out of both the Ferro and Gitea in one command. Otherwise the still-live Gitea session would sign them straight back in.

**Blocked by:** 02 (the line over the field)

**Status:** done

- [x] Any 401 from the API sets the page's location to `/auth/login`.
- [x] `logout` POSTs the Ferro logout, then navigates to Gitea's sign-out.
- [x] Today's signed-out page and its "sign out of Gitea too" link are removed.
- [x] A non-admin's login still ends at the server's refusal, with no redirect loop.
- [x] The browser check covers a 401 navigating to `/auth/login`, and `logout` POSTing then navigating to Gitea's sign-out.

## Notes

- `api(url, init)` in `web/src/data.js` is `fetch` plus the one 401 rule: a 401 does `location.assign("/auth/login")`. `getJSON` (so `useJSON`, `lookup`, `prefetch`), `post` (so `startChat`), `confirm.js`'s `[y/N]` POST and the Memory save's PUT all call it, so no view handles 401 itself. The Run's `EventSource` does not: it cannot read a status, and a Run's view polls other URLs that do.
- `logout` is a `COMMANDS` entry (`go: () => ({ logout: true })`, parsed to `{ type: "logout" }`), so `help` and Tab completion list it. The shell POSTs `/auth/logout` and, when that answers ok, `location.assign("/gitea/user/logout")` (a failed POST prints `logout: <status> <reason>` and goes nowhere, so the Operator is not left half signed out). The old signed-out page and its link were already gone with ticket 08's `OldViews`; nothing of them remained.
- Gitea's sign-out is a plain GET at this repo's version (nixpkgs' Gitea 28.3.0): its own navbar template links to it with `<a href="{{AppSubUrl}}/user/logout">` (`templates/base/head_navbar.tmpl`), and no CSRF token is needed. Checked against the real binary: a throwaway Gitea (sqlite, `gitea web`) with an admin, curl logged in (`/user/settings` 200), `GET /user/logout` answered 303 to the root, and `/user/settings` then 303'd to `/user/login`. It was not tried inside the VM; the path there is `/gitea/user/logout` through the proxy, as the old page's link used it.
- Gitea lands the browser on its own home after sign-out, not on a Ferro page; that is its page, not a Ferro "signed out" page. The next visit to the Ferro redirects to `/auth/login`, which goes to the Gitea login since both sessions are gone.
- Non-admin, no loop: no code was needed. `/auth/*` is merged after `auth::require` (`src/main.rs`), and `callback` answers a non-admin with a plain `403 only Gitea admins may sign in` without creating a session. The browser is on that response, not in the SPA, so no API call can 401 and the new rule never runs; the server's page redirect to `/auth/login` is only for a page load without a session, which the 403 is not. Verified by reading those two paths, not by running a non-admin login; the browser check's mock has no non-admin.
- Browser check (`question-card`): a lapsed GET (the shell's poll) and a lapsed POST (`chat dev hello`) each reach `/auth/login`; `logout` makes `POST /auth/logout` then `GET /gitea/user/logout`, in that order; `help` lists `logout`. Red first: the 401 wait timed out before any of the change. Green after, and twice more with `--rebuild`. No backend change, so no cargo run.
