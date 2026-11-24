# 136: Runs cannot reach the Operator's LAN

**What to build:** A Run's outbound traffic can't reach the Operator's host on any of its addresses, or any other machine on the host's private networks, while the internet, DNS and Gitea on the Run's own loopback still work. Ticket 73 blocked only the qemu gateway (`10.0.2.2`, `fec0::2`) and the guest's own non-loopback addresses (`runBlockedAddresses` and the `ferro-runs` nftables table). The microVM's qemu user-mode NIC has no `restrict`. So a connection a Run makes to the host's LAN address (say `192.168.1.10:22`) or to another LAN machine is opened by qemu from the host itself, and any service bound on the LAN answers: host sshd, a NAS, a router's admin page. That breaks ADR 0001's "the VM boundary is what protects the host". Found reviewing docs tickets 04–06: the `ferro` skill claimed "Out of reach: the Operator's machine", and nothing backed it.

`restrict=on` on the NIC is not the fix, because it would cut the internet as well. The likely smallest fix is to extend the `ferro-runs` table: drop pool-user and nixbld traffic to the private, link-local and CGNAT ranges (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `169.254.0.0/16`, `100.64.0.0/10`, `fc00::/7`, `fe80::/10`). Two exceptions keep things working:
- the qemu DNS server (`10.0.2.3:53`, or whatever the guest resolves through), which pasta reaches as the pool user;
- the user-mode subnet itself, apart from the gateway, if pasta needs it.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Pool-user and nixbld traffic to every private, link-local and CGNAT range is dropped, in both IPv4 and IPv6. DNS resolution and outbound internet still work from a Run, from a container in a Run, and from a fixed-output build a Run starts.
- [ ] The Operator can allow named LAN addresses or ranges for Runs with one host option, for example a LAN proxy or package mirror. It defaults to none, its description says what opening one exposes, and `docs/options.md` is regenerated.
- [ ] Find out first whether anything the Ferro itself needs is made by a pool user to a private address, and keep it working. Candidates: provider calls on a LAN custom endpoint (`baseUrl`), the web search, Pi's own fetches, and nix substituters on a LAN cache. Write down in the Notes, with evidence, which process makes each call.
- [ ] A VM test shows the change on both sides:
  - Blocked: a Run cannot reach a service on a private address on the host's side of the user-mode network, standing in for the Operator's LAN. A stand-in node on a 192.168 or 10/8 test VLAN reached through the NAT will do.
  - Allowed: the Run still reaches the `outside` node, its DNS still resolves, and an address the allow option opens is reachable.

  The boot checks' `outside` node probably sits on a private test VLAN itself. Decide how "internet" is stood in for (a public-range address on the test VLAN, or the allow option), and say so.
- [ ] The test goes red on the current table and green with the fix.
- [ ] Once proven, the `ferro` skill states the LAN as out of reach (ticket docs/04 removed the claim, docs/06a). ADR 0001's Consequences says what the VM boundary covers.
