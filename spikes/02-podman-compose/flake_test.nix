# Ticket 60: the flake in spike 02's compose scenario, as a loop. `up -d` and `down` of the two-service stack, `iters` times, on
# the production launch recipe (nix/guest.nix runNs and the unit settings of ferro-run).
#   nix-build flake_test.nix --arg patched false   fails on the first `up -d` (asserted: the test passes when it does)
#   nix-build flake_test.nix --arg patched true    passes all `iters` runs, no retry (asserted)
{ patched ? true, iters ? 20 }:
let
  pkgs = import <nixpkgs> { };
  img = pkgs.dockerTools.buildImage {
    name = "spike";
    tag = "latest";
    copyToRoot = pkgs.buildEnv { name = "r"; paths = [ pkgs.python3 pkgs.curl pkgs.busybox ]; };
    config.Cmd = [ "/bin/sh" ];
    config.Env = [ "PATH=/bin" ];
    extraCommands = "mkdir -m 1777 tmp";
  };
  compose = pkgs.writeText "compose.yaml" ''
    services:
      web:
        image: outside:5000/spike:latest
        command: sh -c "echo $$POOL_USER > /tmp/index.html && cd /tmp && python3 -m http.server 8080"
        environment: [POOL_USER]
        ports: ["8080:8080"]
      probe:
        image: outside:5000/spike:latest
        command: sh -c "while true; do curl -s web:8080; sleep 1; done"
        depends_on: [web]
  '';
  inner = pkgs.writeShellScript "inner" ''
    printf '[engine]\ncgroup_manager="cgroupfs"\nevents_logger="file"\n' > $HOME/containers.conf
    export CONTAINERS_CONF=$HOME/containers.conf
    podman system service --time=0 unix://$XDG_RUNTIME_DIR/podman.sock >$HOME/svc.log 2>&1 &
    svc=$!
    export DOCKER_HOST=unix://$XDG_RUNTIME_DIR/podman.sock
    sleep 2
    docker pull outside:5000/spike:latest 2>&1 | tail -2
    fails=0
    for i in $(seq ${toString iters}); do
      T0=$(date +%s)
      docker compose -f ${compose} up -d >$HOME/up.log 2>&1
      up=$(docker ps --filter status=running --format '{{.Names}}' | sort | tr '\n' ' ')
      for k in 1 2 3 4 5 6 7 8 9 10; do # the stack is up; its web service takes a moment to listen
        seen=$(docker exec store-probe-1 curl -s --max-time 3 web:8080 2>&1)
        [ "$seen" = "$POOL_USER" ] && break; sleep 1
      done
      echo "iter $i: $(( $(date +%s) - T0 ))s running: $up probe sees: $seen"
      if [ "$up" != "store-probe-1 store-web-1 " ] || [ "$seen" != "$POOL_USER" ]; then
        fails=1; echo "FAIL iter $i"; tail -3 $HOME/up.log | cut -c1-200; docker images; tail -5 $HOME/svc.log | cut -c1-300
        docker ps -a --format '{{.Names}}: {{.Status}} {{.State}}'
        for c in web probe; do docker inspect store-$c-1 --format "$c: {{.State.Status}} {{.State.Error}}"; done; break
      fi
      docker compose -f ${compose} down -t 1 >/dev/null 2>&1
    done
    echo "TOTAL FAILS: $fails"
    kill $svc
  '';
  # nix/guest.nix runNs, with the unit's HOME and runtime directory.
  outer = pkgs.writeShellScript "outer" ''
    export _CONTAINERS_USERNS_CONFIGURED=done _CONTAINERS_ROOTLESS_UID=$(id -u) _CONTAINERS_ROOTLESS_GID=$(id -g)
    exec unshare --user --map-root-user --map-auto --mount -- sh -ec '
      mount -t tmpfs none /run/systemd
      NS=$XDG_RUNTIME_DIR/pasta-ns; touch "$NS"
      unshare --net="$NS" true
      pasta --config-net -t none -u none -U none --no-map-gw -T 3000 --netns "$NS" >/dev/null
      exec nsenter --net="$NS" -- ${inner}'
  '';
in
pkgs.testers.runNixOSTest {
  name = "podman-pasta-spike";
  nodes.outside = { pkgs, ... }: {
    networking.firewall.allowedTCPPorts = [ 5000 ];
    services.dockerRegistry = { enable = true; listenAddress = "0.0.0.0"; openFirewall = true; };
    environment.systemPackages = [ pkgs.skopeo ]; virtualisation.containers.enable = true;
  };
  nodes.guest = { pkgs, ... }: {
    virtualisation.memorySize = 2048;
    virtualisation.diskSize = 6144;
    virtualisation.podman = { enable = true; dockerCompat = true; package = if patched then import ../../nix/podman.nix pkgs.podman else pkgs.podman; };
    virtualisation.containers.registries.settings.registry = [{ location = "outside:5000"; insecure = true; }];
    users.users = {
      pool1 = { isNormalUser = true; autoSubUidGidRange = true; };
      pool2 = { isNormalUser = true; autoSubUidGidRange = true; };
    };
    environment.systemPackages = [ pkgs.passt pkgs.docker-compose pkgs.curl ];
  };
  testScript = ''
    start_all()
    outside.wait_for_open_port(5000)
    outside.succeed("skopeo copy --dest-tls-verify=false docker-archive:${img} docker://localhost:5000/spike:latest")
    guest.wait_for_unit("multi-user.target")
    # the unit settings of ferro-run
    guest.execute(
        "systemd-run --wait --pipe --collect -p User=pool1 -p Delegate=yes -p RuntimeDirectory=pool1 -p WorkingDirectory=/home/pool1 "
        "-p PrivateTmp=yes -p PrivateIPC=yes -p TemporaryFileSystem=/dev/shm:mode=1777 "
        "-E PATH=/run/wrappers/bin:/run/current-system/sw/bin -E XDG_RUNTIME_DIR=/run/pool1 -E HOME=/home/pool1 -E POOL_USER=pool1 "
        "-- ${outer} 2>&1 | tee /tmp/out.log"
    )
    out = guest.execute("grep -E '^(iter|FAIL|TOTAL)' /tmp/out.log; grep -E 'level=(error|warning)' /home/pool1/svc.log | cut -c1-300 | tail -15; cat /tmp/out.log | tail -20")[1]
    print(out)
    if ${if patched then "True" else "False"}:
        assert "TOTAL FAILS: 0" in out and "iter ${toString iters}:" in out, "the stack did not come up ${toString iters} times in a row"
    else:
        assert "TOTAL FAILS: 1" in out, "the flake did not reproduce"
  '';
}
