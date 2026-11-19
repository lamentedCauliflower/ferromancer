# 61: Share only declared secrets into the Ferro

**What to build:** Only the secret files the Ferro config declares (the Operator password and the provider key files) reach the guest. Today the host shares the whole `secretsDir`, which defaults to sops-nix's `/run/secrets`, so every host secret is visible inside the VM, the very sandbox ADR 0001 relies on. Found while reviewing ticket 07.

**Blocked by:** 07 (Secrets share into the guest)

**Status:** done

- [x] The guest sees exactly the declared secret files and nothing else from the host's secrets directory
- [x] The default no longer shares sops-nix's `/run/secrets` wholesale, e.g. a host unit copies the declared files into a dedicated root-only directory that is shared instead
- [x] Rotating a secret on the host reaches the guest on the next Ferro start (the copy replaces stale files, checked; that systemd reruns the oneshot on each start is by design, not run on a real host)
- [x] A check fails (`secrets-share` runs the real copy command on a directory with an undeclared file; eval-level asserts the share source is the staging dir, not `secretsDir`) if an undeclared file in the host secrets directory would be visible in the guest
- [x] The boot VM test still shows the service can read its credentials and pool users cannot
