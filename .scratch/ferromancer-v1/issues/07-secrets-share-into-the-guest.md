# 07: Secrets share into the guest

**What to build:** Secret files referenced by host paths (e.g. sops-nix secret paths) are exposed read-only inside the guest, readable by the Ferromancer service and by nothing else in the VM.

**Blocked by:** 03 (Boot a microVM with Postgres and Gitea)

**Status:** done

- [x] ~~Provider `apiKeyFile` paths declared in Nix are readable by the Ferromancer service in the guest~~ Superseded by ticket 16: only each Run's own unit reads its provider key, through `LoadCredential`; the backend doesn't
- [x] Workspace pool users cannot read the secrets
- [x] Secrets never enter the Nix store
- [x] A VM test asserts readability for the service and denial for a pool user
