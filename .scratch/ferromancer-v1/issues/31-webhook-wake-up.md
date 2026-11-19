# 31: Webhook wake-up

**What to build:** A system-wide Gitea webhook, HMAC-verified, triggers an early sweep, so Runs start within seconds of an assignment, review request or repo creation. The sweep remains the source of truth (ADR 0004).

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] The webhook is configured by bootstrap, and loopback delivery is allowed
- [ ] Deliveries with a bad signature are rejected
- [ ] A VM test: a Run starts within a few seconds of assignment, well under the sweep interval
- [ ] With the webhook disabled, Runs still start on the next sweep
