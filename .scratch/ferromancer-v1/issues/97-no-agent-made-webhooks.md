# 97: No Agent-made webhooks

**What to build:** Ticket 31 set Gitea's `webhook.ALLOWED_HOST_LIST = loopback` so the system hook can reach the backend on `127.0.0.1:8080`. That lets every webhook deliver to the guest's loopback, not only Ferro's. An owner Agent that creates a repo is its admin until the protection runs (ticket 68; about 2 s now with the webhook), and in that window it can add a repo webhook pointing at any loopback service (the backend's port, nginx, Postgres' port). Ticket 68 strips the admin access and resets protection, but leaves the webhook, which then fires on every event: a standing server-side request from Gitea into the guest that ticket 73's Run firewall doesn't cover. Found reviewing ticket 31.

**Blocked by:** 31 (Webhook wake-up)

**Status:** ready-for-agent

- [ ] The per-repo protection (`protect_one` and the sweep) deletes every repo webhook on org repos, and every org-level webhook, not made by Ferro; the system hook is untouched (Operator-made repo hooks: decide from the spec whether the Operator may keep them, e.g. only hooks created by the Operator's user survive, and say so)
- [ ] `ALLOWED_HOST_LIST` is as narrow as Gitea allows for the system hook to still deliver (check whether an exact `127.0.0.1` entry is tighter than `loopback`, and whether ports can be restricted)
- [ ] A VM test: an owner Agent creates a repo and immediately adds a webhook to `http://127.0.0.1:8080/` and to another loopback port; within one protection pass the hook is gone, and no delivery to those targets is recorded after that
