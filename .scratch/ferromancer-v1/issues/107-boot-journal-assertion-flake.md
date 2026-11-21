# 107: Boot journal assertion flake

**What to build:** `nix/boot-test/boot.py` asserts `journalctl -u ferromancer | grep -q 'ferro/config'` finds nothing, meaning the sweep reads the Config Mirror without a skip line. But a transient, retried line ("protecting new ferro/config failed … 403", from the repo-created webhook racing protection) also matches, so `boot` failed once during ticket 45 and passed on rerun. Found reviewing ticket 45.

**Blocked by:** 45 (Escalation count linking to Gitea)

**Status:** ready-for-agent

- [ ] The assertion matches only the sweep's skip line it means to exclude, not any line naming the repo
- [ ] Whether the transient 403 while protecting the new Config Mirror is itself a bug (it retries and succeeds) is decided and recorded in this ticket
- [ ] `boot` passes 5 times in a row under ticket 84's load
