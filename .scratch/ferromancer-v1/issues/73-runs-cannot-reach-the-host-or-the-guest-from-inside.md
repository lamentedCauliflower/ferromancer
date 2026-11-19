# 73: Runs cannot reach the host or the guest from inside

**What to build:** A Run's outbound traffic can't reach the host machine or the guest's own services. The microVM uses qemu user-mode networking, where the guest's gateway `10.0.2.2` is redirected to the host's `127.0.0.1`. Runs get outbound internet through pasta and the guest's network stack, so a Run can connect to `10.0.2.2:<port>` and reach every loopback service on the Operator's host, including the host-forwarded port back into the guest's nginx. Ticket 19's VM test also showed a Run reaching nginx on the guest's non-loopback address. Pasta's `--no-map-gw` only covers the namespace's own gateway mapping, not where the guest routes the traffic next. A guest firewall rule on traffic from the Workspace pool users (pasta runs as the pool user, so `meta skuid` matches it) is likely the smallest fix. Found reviewing ticket 19.

**Blocked by:** 19 (Each Run gets its own pasta namespace)

**Status:** ready-for-agent

- [ ] Traffic from Workspace pool users to the qemu gateway (`10.0.2.2`) and to the guest's own non-loopback addresses is dropped; DNS (`10.0.2.3:53`, or whatever the guest resolves through) and the internet still work
- [ ] The rule follows the pool's declared users, so it can't drift from the pool
- [ ] Ticket 19's explicit 'reaches nginx on the guest's other address' exception is removed from the boot test and becomes a refusal
- [ ] A VM test shows a Run can't reach a service listening on the test host's side of the user-mode network, or an equivalent stand-in, and still reaches the `outside` node
- [ ] Ticket 64's end-to-end test asserts a Run can't reach a listener on the real host's loopback
