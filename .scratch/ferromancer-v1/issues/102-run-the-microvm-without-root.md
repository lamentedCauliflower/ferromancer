# 102: Run the microVM without root

**What to build:** Ticket 59 booted the real `declaredRunner` without root only from a scratch flake: forwards bound to 127.0.0.1, its own secrets dir as the virtiofs source, and virtiofsd started by hand, because microvm.nix's `virtiofsd-run` runs supervisord as `user=root` with `--socket-group=kvm`. An Operator trying Ferromancer (or a developer reproducing a real-VM bug) has no supported way to do this. Found reviewing ticket 59.

**Blocked by:** 59 (Manual real-model smoke test of the full flow)

**Status:** ready-for-agent

- [ ] A documented, supported way (a flake app or `nix run .#dev-vm`) boots a real Ferro as an ordinary user with `/dev/kvm` access: user-mode networking with localhost forwards, a user-owned secrets dir, virtiofsd started without root, volumes in a given directory
- [ ] Secrets are never copied into the Nix store (an eval assertion or the app takes paths as runtime arguments)
- [ ] The README shows the command, and a check builds the app
