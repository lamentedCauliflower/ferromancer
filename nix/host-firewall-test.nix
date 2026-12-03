# Ticket 138: the host rule that keeps qemu (the `microvm` user) from the host's own addresses, run on a real kernel and systemd under both firewalls
# an Operator's host may use. The host module is the real one; the Ferro itself is not started (`autostart = false`, and no KVM here): a process
# running as `microvm` stands in for qemu, with the same uid and so the same match. What it does not run is qemu's slirp, so the guest's side of the
# path (the gateway, a Run's DNS through 10.0.2.3) is covered by the `runs` check and by the guest's own rules.
{ self, pkgs }:
let
  inherit (pkgs) lib;
  py = "${pkgs.python3}/bin/python3";
  # `probe tcp|udp ADDRESS PORT`: prints `open` if a connection (or a datagram and its echo) makes it through in 3 seconds, else `closed`.
  probe = pkgs.writeText "probe.py" ''
    import socket, sys
    proto, addr, port = sys.argv[1], sys.argv[2], int(sys.argv[3])
    try:
        s = socket.create_connection((addr, port), 3) if proto == "tcp" else socket.socket(socket.AF_INET6 if ":" in addr else socket.AF_INET, socket.SOCK_DGRAM)
        if proto == "udp":
            s.settimeout(3); s.sendto(b"x", (addr, port)); s.recv(1)
        print("open")
    except OSError:
        print("closed")
  '';
  echo = pkgs.writeText "echo.py" ''
    import socket
    s = socket.socket(socket.AF_INET6, socket.SOCK_DGRAM); s.bind(("::", 53))
    while True:
        d, a = s.recvfrom(1); s.sendto(d, a)
  '';
  http = port: user: {
    wantedBy = [ "multi-user.target" ];
    serviceConfig = { ExecStart = "${py} -m http.server ${toString port} --bind :: -d /tmp"; } // lib.optionalAttrs (user != null) { User = user; };
  };
  # A Ferro host with one firewall or the other. `flush` makes nftables.service wipe the whole ruleset on every reload and restart.
  hostNode = nftables: { pkgs, ... }: {
    imports = [ self.nixosModules.default ];
    services.ferromancer = {
      enable = true;
      address = "localhost";
      operator = { username = "op"; email = "op@example.com"; passwordFile = "/run/secrets/op"; };
    };
    microvm.vms.ferro.autostart = false;
    networking.nftables = lib.mkIf nftables { enable = true; flushRuleset = true; };
    networking.firewall.allowedTCPPorts = [ 8000 ];
    virtualisation.memorySize = 1024;
    environment.systemPackages = [ pkgs.nftables pkgs.iptables ]; # to look at the rules; the unit uses its own
    systemd.services.http8000 = http 8000 null; # a service the host binds on every address
    systemd.services.http53 = http 53 null;
    systemd.services.echo53 = { wantedBy = [ "multi-user.target" ]; serviceConfig.ExecStart = "${py} ${echo}"; };
    systemd.services.http8080 = http 8080 "microvm"; # qemu's forwarded port
  };
in
pkgs.testers.runNixOSTest {
  name = "ferro-host-firewall";
  nodes.iptables = hostNode false;
  nodes.nftables = hostNode true;
  nodes.peer = { networking.firewall.allowedTCPPorts = [ 8000 ]; systemd.services.http = http 8000 null; };
  testScript = { nodes, ... }: let
    # The host's own addresses besides loopback, in the test VLAN: the IPv4 one and a global-range IPv6 one (what a real host's LAN or ISP gives it).
    addrs = n: builtins.toJSON [ "127.0.0.1" "::1" nodes.${n}.networking.primaryIPAddress nodes.${n}.networking.primaryIPv6Address ];
  in ''
    ADDRS = {"iptables": ${addrs "iptables"}, "nftables": ${addrs "nftables"}}
    start_all()
    peer.wait_for_unit("http.service")

    def probe(machine, user, proto, addr, port):
        return machine.succeed(f"runuser -u {user} -- ${py} ${probe} {proto} {addr} {port}").strip()

    def check(machine, name):
        for a in ADDRS[machine.name]:
            # Without the rule root and qemu's user alike reach every service the host binds; with it only root does.
            assert probe(machine, "root", "tcp", a, 8000) == "open", (name, "root", a)
            assert probe(machine, "microvm", "tcp", a, 8000) == "closed", (name, "microvm reaches the host's own", a)
            # DNS: port 53 stays open to qemu on the host's own addresses, tcp and udp (the stub resolver).
            assert probe(machine, "microvm", "tcp", a, 53) == "open", (name, "tcp 53", a)
            assert probe(machine, "microvm", "udp", a, 53) == "open", (name, "udp 53", a)
            # The forwarded port: a client's connection to qemu's listener, its replies are not new connections.
            assert probe(machine, "root", "tcp", a, 8080) == "open", (name, "forwarded port", a)
        # Anything that is not the host's own is untouched: the internet's stand-in.
        assert probe(machine, "microvm", "tcp", "peer", 8000) == "open", (name, "peer")

    for name, machine in [("iptables", iptables), ("nftables", nftables)]:
        machine.wait_for_unit("ferromancer-host-firewall.service")
        machine.wait_for_unit("http8080.service")
        machine.wait_for_unit("echo53.service")
        print(machine.execute("nft list table inet ferromancer-host")[1])  # for the log; the probes below are the test
        check(machine, name)

    # The iptables host's own firewall is the iptables one (nixos-fw is its chain) and keeps working beside the rule, also after it restarts.
    iptables.succeed("iptables -S | grep -q nixos-fw")
    iptables.succeed("systemctl restart firewall")
    iptables.succeed("nft list table inet ferromancer-host")
    check(iptables, "iptables, firewall restarted")

    # The nftables host flushes the whole ruleset on a reload and a restart: the rule is loaded again after it each time.
    nftables.succeed("nft list table inet nixos-fw")
    for action in ["reload", "restart"]:
        nftables.succeed(f"systemctl {action} nftables")
        nftables.wait_until_succeeds("nft list table inet ferromancer-host", timeout=30)
        check(nftables, "nftables, " + action)
  '';
}
