# 109: Gitea state survives an unclean stop

**What to build:** Ticket 64 found that killing the dev VM (Ctrl-C, no clean shutdown) corrupts Gitea's JWT signing key, so Gitea fails after restart; only a clean ACPI shutdown restarts cleanly. A host crash or power loss would do the same to a real Ferro. Found reviewing ticket 64.

**Blocked by:** 64 (Host-to-Ferro end-to-end test)

**Status:** ready-for-agent

- [ ] Reproduce: kill the VM hard after first boot and record exactly what is corrupt (the key file empty or truncated, under `/state/gitea`)
- [ ] Fix the root cause (e.g. the key is written once and fsynced, the volume's ext4 is mounted so that a fresh file survives, or Gitea's key regenerates when unreadable), not just the symptom
- [ ] `nix run .#e2e-host` gains a hard-kill restart step that passes
