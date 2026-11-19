# 13: Run supervisor with Workspace pool

**What to build:** Ferromancer can start a Run for an Agent: it takes a free user from a declarative Workspace pool, wipes its home, and runs Pi (the fake Pi for now) as a transient systemd unit under that user. A Run row records its lifecycle. Triggered internally for now, with no scheduler yet.

**Blocked by:** 05 (Backend serves / with database migrations), 12 (Fake Pi and Rust Pi RPC client), 66 (Ferro VM options: size, run cap and address)

**Status:** ready-for-agent

- [ ] The pool size equals the global concurrent-Run cap, and pool users are declared in NixOS with subuid/subgid ranges
- [ ] The transient unit uses the settings proven in spike 02 (`User=<pool>`, `Delegate=yes`, `RuntimeDirectory=<pool>`, `XDG_RUNTIME_DIR` set, setuid wrappers first on `PATH`), so tickets 19 and 20 only add the namespace launch
- [ ] A Run gets a home that is empty at start and wiped at the end
- [ ] A Run's processes run as its pool user and can't read another pool user's home
- [ ] The Run row moves from starting to running to succeeded or failed, with timestamps and exit reason
- [ ] A VM test starts a fake-Pi Run and asserts the above
