# 103: Guest Nix database and GC in a real VM

**What to build:** Ticket 59 found `ferromancer-nix-db` (ticket 21's persistent Nix database) is pulled in only by `nix-daemon`, so root using Nix directly in the guest before the daemon starts sees a fresh database and its paths are lost on restart. Also, the weekly `nix-gc` timer has never run in a real VM. Found reviewing ticket 59.

**Blocked by:** 59 (Manual real-model smoke test of the full flow)

**Status:** ready-for-agent

- [ ] The Nix database mount is ordered before anything that can use Nix (`local-fs.target` or `RequiresMountsFor=/nix/var/nix/db` for nix-daemon and the socket), and a VM test shows root's direct `nix-store --realise` path survives a restart
- [ ] `nix-gc` is started by hand in the `nix` check and removes an unreferenced path while keeping a live Run's GC root
