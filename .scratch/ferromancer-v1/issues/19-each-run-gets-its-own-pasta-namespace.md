# 19: Each Run gets its own pasta namespace

**What to build:** Every Run's processes start inside their own pasta network namespace, so services and ports a Run binds are private to it while outbound internet works.

**Blocked by:** 01 (Spike: isolate a pool user's network with pasta), 13 (Run supervisor with Workspace pool)

**Status:** ready-for-agent

- [ ] Two concurrent fake-Pi Runs both bind the same port successfully
- [ ] Runs reach the internet and the in-VM Gitea
- [ ] A Run cannot reach ports bound by another Run
- [ ] A VM test covers the above
