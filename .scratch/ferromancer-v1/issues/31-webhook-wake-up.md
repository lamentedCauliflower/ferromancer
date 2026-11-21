# 31: Webhook wake-up

**What to build:** A system-wide Gitea webhook, HMAC-verified, triggers an early sweep, so Runs start within seconds of an assignment, review request or repo creation. The sweep remains the source of truth (ADR 0004).

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** done

- [x] The webhook is configured by bootstrap, and loopback delivery is allowed
- [x] Deliveries with a bad signature are rejected
- [x] A repository-created event runs the protection sweep for that repo at once, closing the window (up to one sweep interval) in which the creating owner Agent still holds the repo admin Gitea gives creators and could push to or weaken `main` (found reviewing ticket 68)
- [x] A VM test: a Run starts within a few seconds of assignment, well under the sweep interval
- [x] With the webhook disabled, Runs still start on the next sweep
- [x] The webhook endpoint is exempt from ticket 74's same-origin check, since Gitea sends no `Origin`; it authenticates by the webhook's HMAC signature instead, and an unsigned or wrongly signed request is refused (found reviewing ticket 74)

**Done as:** bootstrap (`nix/guest.nix`) makes one system webhook `ferromancer` through the admin token: `POST /admin/hooks` with `is_system_webhook`, URL `http://127.0.0.1:8080/api/hooks/gitea`, JSON, events `repository`, `issue_assign`, `pull_request_assign`, `pull_request_review_request`. It is kept while its URL, events and active flag match and the secret file exists, else deleted and made again. Gitea never shows a hook's secret again, so the 24-byte hex secret (`/state/ferromancer-oauth/webhook-secret`, 0640 gitea:ferromancer, made once like the token) is the pair's other half: a lost file means a new secret and a new hook. Gitea's `security.ALLOWED_HOST_LIST = loopback` lets it deliver (in Gitea 28 the `[webhook]` key is deprecated in its favour).

The endpoint (`src/hooks.rs`) checks `X-Gitea-Signature` (hex HMAC-SHA256 of the body, `hmac` crate, constant time) against the file, read per delivery, and answers 401 for a missing or wrong one, an empty secret never verifying. It is merged after the CSRF layer, so Gitea's missing `Origin` does not matter. nginx answers 404 for the exact path, so only the guest itself reaches it (a peer check on the loopback would be useless: nginx is a loopback peer too); the HMAC guards it regardless.

A valid delivery calls `Notify::notify_one`. A `Notify` keeps at most one permit, so a burst costs one extra sweep, never a queue. The loop sleeps `select!` on the timer and the `Notify`; a wake-up runs only the sweep (not provisioning or the protection of every repo), and never moves the periodic pass, which stays due on its own deadline. A repository-created event for the org also runs `protect_one` for that repo at once. The sweep stays the truth: nothing else reads the payload.

Review requests: the evaluator starts no review until the newest request is 5 s old (ticket 96). A `pull_request_review_request` delivery therefore also wakes the sweep 6 s later (`REQUESTS_SETTLE` + 1), so a review starts about 6-7 s after its request instead of up to a minute. A burst of requests leaves a few early wake-ups that find nothing yet runnable and the last one, 6 s after the last request.

Verified by the `webhook` check (periodic sweep 600 s, so only a delivery can explain what happens within seconds): repo protected and creator admin gone 1.8 s after creation, push to `main` refused; Run started 1.3 s after an assignment; review Run started 6.7 s after the request; unsigned, wrong, other-body, other-secret and `X-Hub-Signature-256`-only deliveries get 401, a signed one 204 (also with a foreign `Origin`); `http://<guest ip>/api/hooks/gitea` gets 404 and port 8080 is not reachable on it; bootstrap rerun keeps the hook's id and recreates a deleted one; with the hook deleted and a 3 s periodic sweep, an assignment still gets its Run. Unit test `hooks::tests::only_the_secrets_hmac_of_the_body_verifies` (RFC 4231 vector). Not tested: coalescing of a burst (it is `Notify`'s contract).
