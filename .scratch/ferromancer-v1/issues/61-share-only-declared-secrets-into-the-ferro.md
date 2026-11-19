# 61: Share only declared secrets into the Ferro

**What to build:** Only the secret files the Ferro config declares (the Operator password and the provider key files) reach the guest. Today the host shares the whole `secretsDir`, which defaults to sops-nix's `/run/secrets`, so every host secret is visible inside the VM, the very sandbox ADR 0001 relies on. Found while reviewing ticket 07.

**Blocked by:** 07 (Secrets share into the guest)

**Status:** ready-for-agent

- [ ] The guest sees exactly the declared secret files and nothing else from the host's secrets directory
- [ ] The default no longer shares sops-nix's `/run/secrets` wholesale, e.g. a host unit copies the declared files into a dedicated root-only directory that is shared instead
- [ ] Rotating a secret on the host reaches the guest on the next Ferro start
- [ ] A check fails if an undeclared file in the host secrets directory would be visible in the guest
- [ ] The boot VM test still shows the service can read its credentials and pool users cannot
