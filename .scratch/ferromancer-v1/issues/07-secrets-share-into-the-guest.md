# 07: Secrets share into the guest

**What to build:** Secret files referenced by host paths (e.g. sops-nix secret paths) are exposed read-only inside the guest, readable by the Ferromancer service and by nothing else in the VM.

**Blocked by:** 03 (Boot a microVM with Postgres and Gitea)

**Status:** ready-for-agent

- [ ] Provider `apiKeyFile` paths declared in Nix are readable by the Ferromancer service in the guest
- [ ] Workspace pool users cannot read the secrets
- [ ] Secrets never enter the Nix store
- [ ] A VM test asserts readability for the service and denial for a pool user
