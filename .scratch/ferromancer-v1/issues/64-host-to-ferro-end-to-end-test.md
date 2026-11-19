# 64: Host-to-Ferro end-to-end test

**What to build:** A test that boots the real microVM from a host config built with the `services.ferromancer` module, and reaches it from the host. The existing boot test runs the guest config in an ordinary test VM. That leaves qemu port forwarding, the virtiofs secrets share and the host module untested at runtime: tickets 04 and 05 claim reachability from the host, but nothing exercises it. Found while reviewing tickets 03–07.

**Blocked by:** 04 (Serve Gitea at /gitea/ and reach it from the host), 05 (Backend serves / with database migrations), 07 (Secrets share into the guest), 73 (Runs cannot reach the host or the guest from inside)

**Status:** ready-for-agent

- [ ] A NixOS test (nested virtualisation) or a documented manual script boots the host config and the Ferro microVM
- [ ] From the host: `/` shows the backend, `/gitea/` serves Gitea, and a clone and push through the forwarded port work
- [ ] The guest reads a secret that came through the host share
- [ ] State survives a host-side restart of the microVM unit
- [ ] If nested virtualisation isn't available in CI, the manual script's last successful run is recorded in the ticket
