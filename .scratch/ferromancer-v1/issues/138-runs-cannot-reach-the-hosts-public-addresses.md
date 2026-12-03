# 138: Runs cannot reach the host on its public addresses

**What to build:** Ticket 136 drops Runs' traffic to the private, link-local and CGNAT ranges in the guest's `ferro-runs` table. The host's public addresses are not in those ranges. Most home LANs with IPv6 give the host a global IPv6 address, and a rented server with no NAT has a public IPv4 one. qemu's user-mode NIC opens a Run's connection to such an address from the host itself. Linux delivers that connection through the host's loopback, which the NixOS firewall trusts. So any service the host binds on every address answers a Run, even one the host's firewall keeps from the internet: a database, a dev server, sshd behind a port rule. ADR 0001's Consequences names this gap (commit 07073c2).

The guest cannot close this gap, because it does not know the host's addresses, and they change. The host can. qemu runs as the `microvm` user, so a host rule on that uid can drop the new connections qemu makes to the host's own addresses (`fib daddr type local` in nftables).

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The host module drops new outbound connections that qemu makes to any address of the host's own, loopback included, in IPv4 and IPv6. qemu runs as whichever uid `microvm@ferro` uses: check it, don't assume. This also closes the gateway (`10.0.2.2`, `fec0::2`) for the whole guest, not only for Runs. Find out whether anything in the guest uses the gateway, and say in the Notes.
- [ ] Two things keep working. Give evidence for each in the Notes:
  - **The forwarded port.** The Operator reaches the Ferro from the host itself (`http://localhost`) and from the LAN. Replies on those connections are not new connections.
  - **DNS.** qemu's resolver (`10.0.2.3`) forwards to the nameservers in the host's `/etc/resolv.conf`. On many hosts that is a local stub (`127.0.0.53`, or a local dnsmasq or unbound). Port 53 on the host's own addresses stays open to qemu.
- [ ] It works whichever firewall the Operator's host uses: NixOS's iptables firewall, its nftables firewall, or none. It does not switch the host's firewall backend, or enable `networking.nftables`, on the Operator's behalf. Say in the Notes how this is done, for example a table of its own loaded by a unit of its own.
- [ ] `runAllowedAddresses` cannot open the host's own addresses, and its description says so. Say in the Notes whether an Operator who wants Runs to reach a service on the host needs an option for it (ticket 136 left the gateway closed with none).
- [ ] A test on a real host and microVM shows the rule works. Use the e2e host test (`nix run .#e2e-host`, ticket 64) unless there is a better place, and say what host you ran it on. It shows:
  - **Blocked:** from inside the guest, as root (so the guest's own `ferro-runs` table plays no part), a connection to a listener on the host's non-loopback address is refused, and so is one to the host's loopback through the gateway.
  - **Still working:** a Run, or a process as a pool user, resolves a name and reaches the internet. This also exercises ticket 136's DNS exception (`10.0.2.3`, `fec0::3`), which no test has yet run on a real microVM.
- [ ] The test goes red without the host rule and green with it.
- [ ] Once that is proven, ADR 0001's Consequences says the VM boundary covers the host's public addresses, and the `ferro` skill says the Operator's machine is out of reach.
