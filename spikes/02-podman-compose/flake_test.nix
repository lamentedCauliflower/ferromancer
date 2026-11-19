# Throwaway spike: ticket 02. Rootless podman + compose inside pasta ns, as pool user.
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
  probe = pkgs.writeShellScript "probe" ''
    set -x
    id; cat /proc/self/uid_map
    H=$HOME/pd; mkdir -p $H/root $H/cfg
    cat > $H/cfg/storage.conf <<C
    [storage]
    driver = "overlay"
    graphroot = "$H/root"
    runroot = "$XDG_RUNTIME_DIR/rr"
    [storage.options]
    ignore_chown_errors = "true"
    C
    cat > $H/cfg/containers.conf <<C
    [engine]
    cgroup_manager = "cgroupfs"
    events_logger = "file"
    tmp_dir = "$XDG_RUNTIME_DIR/libpod"
    static_dir = "$H/libpod"
    volume_path = "$H/volumes"
    [network]
    network_config_dir = "$H/net"
    C
    export CONTAINERS_STORAGE_CONF=$H/cfg/storage.conf CONTAINERS_CONF=$H/cfg/containers.conf
    podman --cgroup-manager=cgroupfs info 2>&1 | grep -iE "graphDriver|rootless|cgroup|network|pasta|slirp|overlay" | head
    podman --cgroup-manager=cgroupfs pull outside:5000/spike:latest 2>&1 | tail -5
    podman --cgroup-manager=cgroupfs run --rm outside:5000/spike:latest sh -c 'id; echo hi' 2>&1 | tail -5
  '';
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
    export CONTAINERS_CONF=$HOME/containers.conf
    printf '[engine]
cgroup_manager="cgroupfs"
events_logger="file"
' > $CONTAINERS_CONF
    podman --log-level=debug system service --time=0 unix://$XDG_RUNTIME_DIR/podman.sock >/tmp/p/svc-$POOL_USER.log 2>&1 &
    export DOCKER_HOST=unix://$XDG_RUNTIME_DIR/podman.sock
    sleep 2
    docker pull outside:5000/spike:latest >/dev/null 2>&1
    docker run --rm outside:5000/spike:latest true && echo WARMED
    fails=0
    for i in 1; do
      docker compose -f ${compose} up -d >/tmp/p/up-$i-$POOL_USER.log 2>&1
      st=$(docker ps -a --format '{{.Names}}={{.Status}}' | tr '
' ' ')
      echo "iter $i: $st"
      if docker ps -a --format '{{.Status}}' | grep -q Created; then
        fails=$((fails+1)); echo "FAIL $i"; tail -3 /tmp/p/up-$i-$POOL_USER.log | cut -c1-200
        grep -n -B25 'not found in' /tmp/p/svc-$POOL_USER.log | grep -v 'oom_score\|Notify\|Received' | cut -c1-260 | tail -30
        for c in web probe; do echo "INSPECT $c: $(docker inspect store-$c-1 --format 'env={{.Config.Env}} cmd={{.Config.Cmd}} ep={{.Config.Entrypoint}} wd={{.Config.WorkingDir}} state={{.State.Status}} err={{.State.Error}}')"; done; podman start store-probe-1 2>&1 | tail -2 | cut -c1-200
        docker compose -f ${compose} up -d >/dev/null 2>&1; echo "RETRY rc=$? -> $(docker ps -a --format '{{.Names}}={{.Status}}' | tr '\n' ' ')"; sleep 3; echo "SELF after retry: $(curl -s --max-time 3 127.0.0.1:8080)"
      fi
      timeout 60 podman rm -fa -t 0 >/dev/null 2>&1; timeout 30 podman network rm -f store_default >/dev/null 2>&1
    done
    echo "TOTAL FAILS: $fails"
  '';
  outer = pkgs.writeShellScript "outer" ''
    export _CONTAINERS_USERNS_CONFIGURED=done _CONTAINERS_ROOTLESS_UID=$(id -u) _CONTAINERS_ROOTLESS_GID=$(id -g)
    exec unshare --user --map-root-user --map-auto --mount -- sh -c '
      mount -t tmpfs none /run/systemd
      NS=$XDG_RUNTIME_DIR/pasta-ns; touch $NS
      unshare --net=$NS true
      pasta --config-net -t none -u none -T none -U none --netns $NS >/dev/null
      exec nsenter --net=$NS -- ${inner}
    '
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
    virtualisation.diskSize = 4096;
    virtualisation.podman = { enable = true; dockerCompat = true; };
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
    guest.succeed("mkdir -p /tmp/p && chmod 777 /tmp/p")
    def run(u, cmd, **kw):
        # mimic supervisor: transient system unit as the pool user, delegated cgroup, own runtime dir
        q = cmd.replace("'", "'\\'''")
        return f"systemd-run --wait --pipe --collect -p User={u} -p Delegate=yes -p RuntimeDirectory={u} -p WorkingDirectory=/tmp/p " \
               f"-E PATH=/run/wrappers/bin:/run/current-system/sw/bin -E XDG_RUNTIME_DIR=/run/{u} -E HOME=/home/{u} -- sh -c '{q}'"
    guest.succeed("${pkgs.python3}/bin/python3 -m http.server 9999 --bind 127.0.0.1 -d ${pkgs.writeTextDir "index.html" "host-loopback"} >/dev/null 2>&1 &")
    guest.sleep(1)
    cmd = " & ".join(run(u, "${outer}").replace("-E HOME", f"-E POOL_USER={u} -E HOME") + f" >/tmp/out-{u}.log 2>&1" for u in ("pool1",)) + " & wait"
    code, out = guest.execute(cmd)
    for u in ("pool1",):
        print("=====", u); print(guest.execute(f"grep -v -e '^ *$' -e 'forwarding rules' /tmp/out-{u}.log | tail -25; echo ---; tail -c 600 /tmp/p/svc-{u}.log")[1])
  '';
}
