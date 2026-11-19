# 31: Webhook wake-up

**What to build:** A system-wide Gitea webhook, HMAC-verified, triggers an early sweep, so Runs start within seconds of an assignment, review request or repo creation. The sweep remains the source of truth (ADR 0004).

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] The webhook is configured by bootstrap, and loopback delivery is allowed
- [ ] Deliveries with a bad signature are rejected
- [ ] A repository-created event runs the protection sweep for that repo at once, closing the window (up to one sweep interval) in which the creating owner Agent still holds the repo admin Gitea gives creators and could push to or weaken `main` (found reviewing ticket 68)
- [ ] A VM test: a Run starts within a few seconds of assignment, well under the sweep interval
- [ ] With the webhook disabled, Runs still start on the next sweep
- [ ] The webhook endpoint is exempt from ticket 74's same-origin check, since Gitea sends no `Origin`; it authenticates by the webhook's HMAC signature instead, and an unsigned or wrongly signed request is refused (found reviewing ticket 74)
