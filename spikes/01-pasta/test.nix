# Throwaway spike: ticket 01. Two pool users, each in its own pasta netns.
let
  pkgs = import <nixpkgs> { };
  srv = pkgs.writeText "srv.py" ''
    import socket, sys
    port, name = int(sys.argv[1]), sys.argv[2]
    s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", port)); s.listen()
    while True:
        c, _ = s.accept(); c.sendall((name + "\n").encode()); c.close()
  '';
  cli = pkgs.writeText "cli.py" ''
    import socket, sys
    host, port = sys.argv[1], int(sys.argv[2])
    s = socket.create_connection((host, port), timeout=3)
    print(s.recv(100).decode().strip())
  '';
in
pkgs.testers.runNixOSTest {
  name = "pasta-spike";
  nodes.outside = { pkgs, ... }: {
    networking.firewall.allowedTCPPorts = [ 8000 ];
    systemd.services.http = {
      wantedBy = [ "multi-user.target" ];
      script = "${pkgs.python3}/bin/python3 -m http.server 8000 -d ${pkgs.writeTextDir "index.html" "hello-internet"}";
    };
  };
  nodes.guest = { pkgs, ... }: {
    users.users.pool1 = { isNormalUser = true; };
    users.users.pool2 = { isNormalUser = true; };
    environment.systemPackages = [ pkgs.passt pkgs.python3 pkgs.curl ];
  };
  testScript = ''
    start_all()
    outside.wait_for_unit("http.service")
    outside.wait_for_open_port(8000)
    guest.wait_for_unit("multi-user.target")

    py = "${pkgs.python3}/bin/python3"
    def as_user(u, cmd):
        return f"runuser -u {u} -- {cmd}"

    # start a listener on 5432 in each pool user's pasta ns (same port, same time)
    for u in ("pool1", "pool2"):
        guest.succeed(f"setsid runuser -u {u} -- pasta --config-net -t none -u none -T none -U none -- {py} ${srv} 5432 {u} >/tmp/{u}.log 2>&1 </dev/null &")
    guest.sleep(2)
    guest.succeed("pgrep -u pool1 -f 'srv.py 5432 pool1'")
    guest.succeed("pgrep -u pool2 -f 'srv.py 5432 pool2'")
    print(guest.succeed("ps -eo user,pid,args | grep -E 'pasta|srv.py' | grep -v grep"))

    # each ns sees only its own listener: enter via nsenter on the srv pid
    def in_ns(u, cmd):
        pid = guest.succeed(f"pgrep -u {u} -f '^{py}.*srv.py 5432 {u}'").split()[0]
        return f"nsenter -t {pid} -U -n --preserve-credentials -- {cmd}"
    for u in ("pool1", "pool2"):
        out = guest.succeed(in_ns(u, f"{py} ${cli} 127.0.0.1 5432"))
        assert out.strip() == u, (u, out)

    # outbound internet from each ns (spawn a fresh pasta ns per check)
    for u in ("pool1", "pool2"):
        out = guest.succeed(f"runuser -u {u} -- pasta --config-net -t none -u none -T none -U none -- curl -s --max-time 5 http://outside:8000/")
        assert "hello-internet" in out, (u, out)

    # cross-ns isolation: pool1 listens on a private port; pool2 ns + host must not reach it
    guest.succeed(f"setsid runuser -u pool1 -- pasta --config-net -t none -u none -T none -U none -- {py} ${srv} 5433 pool1 >/dev/null 2>&1 </dev/null &")
    guest.sleep(2)
    addrs = guest.succeed("ip -4 -o addr show | awk '{print $4}' | cut -d/ -f1").split()
    gw = guest.succeed("ip route show default | awk '{print $3}'").strip()
    print("guest addrs", addrs, "gw", gw)
    targets = ["127.0.0.1", gw] + addrs
    for t in targets:
        # from pool2's ns
        guest.fail(in_ns("pool2", f"{py} ${cli} {t} 5433"))
        # from host netns
        guest.fail(f"{py} ${cli} {t} 5433")
    # and outsider can't reach in
    for t in addrs:
        outside.fail(f"${pkgs.python3}/bin/python3 ${cli} {t} 5433")
        outside.fail(f"${pkgs.python3}/bin/python3 ${cli} {t} 5432")
  '';
}
