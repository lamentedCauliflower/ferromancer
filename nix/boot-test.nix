# The boot test, split into themed checks that each start from a fresh VM (`.#checks.<system>.<name>`): the same
# `ferro` node and Agents, the same Python prelude (./boot-test/prelude.py) and one script per check (./boot-test/<name>.py).
{ self, pkgs }:
let
  inherit (pkgs) lib;
  package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
  # What the fake Pi does in a Task Run: ./boot-test/task-run.sh, which the Rust harness plays too (src/testgitea.rs), so the
  # two cannot drift. It takes the review, implement and resolve skills, whose command blocks the Runs work by.
  # A reviewer's Run (the pull request #2 of the repo it was seeded from, checked out at its head) approves, then tries a merge anyway
  # (Gitea refuses: 405 "User not allowed to merge PR", the reviewer team is off the merge whitelist): Ferromancer's Merge Queue merges.
  # A Task Run only (cwd is the seeded clone): acts in it as the Agent, comments, and closes the issue, since nothing else stops
  # the next sweep from starting another Run.
  taskRun = "sh ${./boot-test/task-run.sh} ${./skills/review/SKILL.md} ${./skills/implement/SKILL.md} ${./skills/resolve/SKILL.md}";
  py = "${pkgs.python3}/bin/python3";
  # A fixed OAuth2 JWT signing key for the check nodes (ticket 121): the guest's preStart finds a whole key and skips its 4096-bit RSA
  # generation, which every fresh VM paid 1.2 s for. Not a secret: the checks sign throwaway tokens in throwaway VMs, and `boot` still runs
  # the real generation path so ticket 109's fix stays tested.
  testJwtKey = pkgs.runCommand "ferro-test-jwt-key" { nativeBuildInputs = [ pkgs.openssl ]; } ''
    mkdir -p $out
    openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:4096 -out $out/private.pem
  '';
  # Every Run of the fake Pi plays this: who am I, was my home empty, can I read the other Run's home, what do I see on
  # the network, what do I leave in /tmp, /var/tmp, /dev/shm and SysV IPC, and what is there afterwards.
  # In the middle it waits while /run/hold exists (not /tmp: that is private to the Run), which is how the test keeps
  # Runs (and so Workspaces) busy.
  # `net`: the check has the `outside` node to reach (the one that asserts the network).
  script = net: pkgs.writeText "fake-pi-script.json" (builtins.toJSON [ [
    { bash = "id -un"; }
    { bash = "ls -A $HOME | wc -l"; }
    # The Pi at work for a while: Runs stay observable as running, and the two started together overlap.
    { bash = "echo mine > $HOME/mine; sleep 3"; }
    { bash = ''for d in /state/workspaces/pool{1,2}/home; do [ "$d" = "$HOME" ] || cat $d/mine; done 2>&1''; }
    { bash = "echo $XDG_RUNTIME_DIR"; }
    { bash = taskRun; }
    # Each Run serves its own name on 4000, the same port in every Run, and on 4000 + its pool number.
    { bash = ''
      who=$(basename $XDG_RUNTIME_DIR); echo $who > $HOME/who
      for p in 4000 400''${who#pool}; do ${py} -m http.server $p -d $HOME >/dev/null 2>&1 & done
      for i in $(seq 100); do curl -sf -m 1 -o /dev/null http://127.0.0.1:4000/who && break; sleep 0.1; done  # until it answers
      echo "own=$(curl -s -m 3 http://127.0.0.1:4000/who)"
      ${lib.optionalString net ''echo "internet=$(curl -s -m 5 http://outside.test:8000/)"''}
      echo "gitea=$(curl -s -m 3 -o /dev/null -w '%{http_code}' http://127.0.0.1:3000/api/healthz)"
      echo "dns=$(sed -n 's/^nameserver //p' /etc/resolv.conf | head -1)"  # a resolver that reads /etc/resolv.conf itself (Nix's curl, Go) must find a nameserver
    ''; }
    { bash = "touch /tmp/m$$ /var/tmp/m$$ /dev/shm/m$$; ipcmk -Q >/dev/null"; }
    { bash = "while [ -e /run/hold ]; do sleep 1; done"; }
    { bash = "echo tmp=$(ls -A /tmp | wc -l) vartmp=$(ls -A /var/tmp | wc -l) shm=$(ls -A /dev/shm | wc -l) ipc=$(ipcs -q | grep -c '^0x')"; }
    # The Agent's bundle: where Pi is pointed, that it is a writable copy, the telemetry and update switches, then its files.
    { bash = ''
      echo "dir=$PI_CODING_AGENT_DIR telemetry=$PI_TELEMETRY offline=$PI_OFFLINE skip=$PI_SKIP_VERSION_CHECK"
      touch $PI_CODING_AGENT_DIR/settings.json $PI_CODING_AGENT_DIR/probe && echo writable
      cat $PI_CODING_AGENT_DIR/settings.json; echo; cat $PI_CODING_AGENT_DIR/APPEND_SYSTEM.md
    ''; }
    # The key of the Agent's provider, in its environment as Pi's models.json reads it.
    { bash = ''echo "key=$FERRO_API_KEY"''; }
    # The Agent's skills, as files in the writable copy (Pi discovers <agent dir>/skills/*/SKILL.md).
    { bash = ''ls $PI_CODING_AGENT_DIR/skills; cat $PI_CODING_AGENT_DIR/skills/hi/SKILL.md 2>/dev/null; sed -n 2p $PI_CODING_AGENT_DIR/skills/ferro/SKILL.md; sed -n 1p $PI_CODING_AGENT_DIR/skills/ferro/GLOSSARY.md; sed -n 2p $PI_CODING_AGENT_DIR/skills/coding-standards/SKILL.md; head -qn1 $PI_CODING_AGENT_DIR/skills/coding-standards/rust.md $PI_CODING_AGENT_DIR/skills/coding-standards/devenv.md''; }
  ] ]);
  prelude = builtins.readFile ./boot-test/prelude.py;
  # Stand in for the internet and the hypervisor's host: machines outside the guest, one a Run must reach, one it must not.
  # The test VLAN is 192.168.1.0/24, a private range, and Runs may not reach any: so "the internet" is a public-range address of `outside` on it
  # (TEST-NET-3, in no blocked range), found by name through `fakehost`'s DNS, and "the Operator's LAN" is more private addresses of `fakehost`:
  # one blocked, one that the allow option opens (`runAllowedAddresses`), one that only answers DNS (`runDnsAddresses`).
  internetIp = "203.0.113.1";
  lanIps = { blocked = "192.168.1.201"; allowed = "192.168.1.202"; dns = "192.168.1.203"; };
  webNode = body: { pkgs, ... }: {
    networking.firewall.allowedTCPPorts = [ 8000 ];
    systemd.services.http = {
      wantedBy = [ "multi-user.target" ];
      script = "${pkgs.python3}/bin/python3 -m http.server 8000 --bind :: -d ${pkgs.writeTextDir "index.html" body}";
    };
    environment.systemPackages = [ pkgs.curl ];
  };
  # The `nix` and `nix-devenv` checks' sample repository (a Run's copy of it is its home's `repo`): a derivation that records when it was built (named by
  # an argument, so that a second build of it, root's in `nix`, is a store path of its own), a fixed-output derivation fetching a URL (hashed as the
  # outside node's page), and a devenv whose inputs are the store's, not GitHub's.
  nixSample = pkgs.linkFarm "ferro-nix-sample" {
    # The tools are imported with `storePath`, so the derivations have them as inputs (a path read from a file has no context).
    "default.nix" = pkgs.writeText "default.nix" ''
      { name ? "ferro-sample" }: let sp = builtins.storePath; in
      derivation { inherit name; system = builtins.currentSystem; builder = "''${sp "${pkgs.bash}"}/bin/bash"; args = [ "-c" "''${sp "${pkgs.coreutils}"}/bin/date +%s%N > $out" ]; }
    '';
    "fod.nix" = pkgs.writeText "fod.nix" ''
      { url }: let sp = builtins.storePath; in derivation {
        name = "ferro-fod-" + builtins.hashString "sha256" url; # a fixed-output path is named by its hash: one per URL, or the second would find the first's output
        system = builtins.currentSystem; builder = "''${sp "${pkgs.bash}"}/bin/bash";
        args = [ "-c" "''${sp "${pkgs.curl}"}/bin/curl -sf -m 5 ''${url} -o $out" ];
        outputHashMode = "flat"; outputHashAlgo = "sha256"; outputHash = "${builtins.hashString "sha256" "hello-internet"}";
      }
    '';
    "devenv.yaml" = pkgs.writeText "devenv.yaml" ''
      inputs:
        nixpkgs:
          url: path:${pkgs.path}
        devenv:
          url: path:${pkgs.devenv.src}/src/modules
    '';
    "devenv.nix" = pkgs.writeText "devenv.nix" ''
      { pkgs, ... }: {
        packages = [ pkgs.hello ];
        enterTest = "hello > test-ran";
      }
    '';
  };
  # What the offline devenv builds its shell, its test and its task config from: the build has no network, so each of their inputs (every output of
  # these, found by walking the derivations of a `devenv shell` and a `devenv test` of the sample) must already be in the guest's store.
  devenvInputs = lib.concatMap (p: if p ? outputs then map (o: p.${o}) p.outputs else [ p ]) (with pkgs; [ stdenv stdenvNoCC hello pkg-config bashInteractive bashNonInteractive glibcLocalesUtf8 perl jq coreutils process-compose libressl bash curl ])
    ++ [ pkgs.path pkgs.devenv.src ];
  # The `containers` check's fake Pi script: every Run builds an image and brings a compose stack up (./boot-test/containers-pi.sh), waits while /run/hold exists, and answers once more.
  containersScript = pkgs.writeText "fake-pi-containers.json" (builtins.toJSON [ [
    { bash = "sh ${./boot-test/containers-pi.sh} ${pkgs.pkgsStatic.busybox}"; }
    { bash = "while [ -e /run/hold ]; do sleep 1; done"; }
    { bash = "echo web=$(curl -s -m 3 http://127.0.0.1:8080/)"; }
  ] ]);
  # The image the `containers` check's stand-in Docker Hub serves as library/ferro-hello:1.
  helloImage = pkgs.dockerTools.buildImage { name = "ferro-hello"; tag = "1"; copyToRoot = pkgs.pkgsStatic.busybox; config.Cmd = [ "/bin/echo" "hello-hub" ]; };
  # `realJwtKey` keeps the guest's own 4096-bit key generation for that check (ticket 121); the others get a fixed test key.
  # `net` adds those two machines (and blocks the second from the Runs); `header` is Python that runs before the prelude;
  # `only` keeps just those Agents; `pi` is the fake Pi script; `timeout` is the Run timeout of the Agent `timer`, in seconds; `workspacesMiB` sizes the Workspaces volume;
  # `memoryMiB` is the node's RAM (the default is the test driver's); `nixStoreMiB` puts the store overlay on a disk of its own, as the microVM does;
  # `extra` is more NixOS config for the node.
  mk = name: { net ? false, header ? (_: ""), only ? null, pi ? script net, timeout ? 20, workspacesMiB ? 1024, memoryMiB ? null, nixStoreMiB ? null, extra ? { }, realJwtKey ? false }: pkgs.testers.runNixOSTest {
    name = "ferro-${name}";
    nodes = lib.optionalAttrs net {
      outside = { ... }: {
        imports = [ (webNode "hello-internet") ];
        networking.interfaces.eth1.ipv4.addresses = [{ address = internetIp; prefixLength = 24; }];
      };
      fakehost = { pkgs, ... }: {
        imports = [ (webNode "hello-host") ];
        networking.interfaces.eth1.ipv4.addresses = map (address: { inherit address; prefixLength = 24; }) (lib.attrValues lanIps);
        networking.firewall.allowedTCPPorts = [ 53 ];
        networking.firewall.allowedUDPPorts = [ 53 ];
        services.dnsmasq = { enable = true; resolveLocalQueries = false; settings = { no-resolv = true; local = "/test/"; host-record = "outside.test,${internetIp}"; }; };
      };
    } // {
      ferro = { nodes, ... }: {
        imports = [ self.nixosModules.guest extra ];
        virtualisation.memorySize = lib.mkIf (memoryMiB != null) memoryMiB;
        # The test driver gives a node one vCPU. Two cost the full suite nothing (495 s either way); four made it ~15 % slower on
        # this 16-core machine, which the checks' concurrency oversubscribes (ticket 112).
        virtualisation.cores = 2;
        ferromancer.runBlockedAddresses = lib.optional net nodes.fakehost.networking.primaryIPAddress;
        # The Run's names come from fakehost's DNS (`outside.test`, not in /etc/hosts), and `outside`'s public address is on the VLAN.
        networking = lib.mkIf net {
          nameservers = [ lanIps.dns ];
          extraHosts = lib.mkForce "${nodes.fakehost.networking.primaryIPAddress} fakehost\n";
          interfaces.eth1.ipv4.routes = [{ address = "203.0.113.0"; prefixLength = 24; }];
        };
        ferromancer.runDnsAddresses = lib.optional net lanIps.dns;
        ferromancer.runAllowedAddresses = lib.optional net lanIps.allowed;
        # What the virtiofs share looks like in the guest: sops-style root-owned 0400 files.
        systemd.tmpfiles.rules = [
          "d /run/host-secrets 0751 root root -"
          "f /run/host-secrets/op 0400 root root - hunter2hunter2"
          "f /run/host-secrets/anthropic 0400 root root - sk-test"
          "f /run/host-secrets/other 0400 root root - sk-other"
          "f /run/host-secrets/websearch 0400 root root - sk-web"
        ];
        ferromancer.maxConcurrentRuns = 2;
        # Ticket 121: a check's database goes away with its VM, so neither initdb nor Postgres's commits wait for the disk (a fresh VM's
        # `gitea migrate` spent 1.5–7 s in per-commit fsyncs, the 7 s while the host's disk was busy). Every check ends with the driver's
        # clean ACPI poweroff, which writes the page cache out, and no check kills a VM under a running database.
        services.postgresql.initdbArgs = [ "--no-sync" ];
        services.postgresql.settings.fsync = "off";
        # The guest's preStart makes the JWT key only when it is missing or unusable; give it one before it looks (mkBefore runs before the
        # guest's mkAfter) so only `realJwtKey` checks pay for the generation. A restart or reboot keeps whatever key is there.
        systemd.services.gitea.preStart = lib.mkIf (!realJwtKey) (lib.mkBefore ''
          [ -s data/jwt/private.pem ] || { install -d -m 0750 data/jwt; install -m 0600 ${testJwtKey}/private.pem data/jwt/private.pem; }
        '');
        ferromancer.chatIdleSeconds = 30; # long enough for the chat sections to finish a turn and send the next message in time
        ferromancer.pi.command = [ "${pkgs.coreutils}/bin/env" "FAKE_PI_SCRIPT=${pi}" "${package}/bin/fake-pi" ];
        ferromancer.operator = { username = "op"; email = "op@example.com"; passwordFile = "/run/host-secrets/op"; };
        # Every check has them all: a few exist to be unhealthy or capped (squat, nokey, badmodel, capped, spender, timer) or to be made so
        # (ghoul), which is harmless until a check does it.
        ferromancer.merger = lib.mkIf (only == null || lib.elem "dev" only) "dev"; # these checks run the guest alone, so the host's rule (a Merger once there is a reviewer) is only mirrored here
        ferromancer.agents = lib.filterAttrs (n: _: only == null || lib.elem n only) {
          boss = { role = "owner"; description = "owns"; model = "anthropic/m"; chat.enable = true; };
          dev = { role = "implementer"; description = "builds"; model = "anthropic/m"; reportsTo = "boss"; thinking = "high"; prompt = "DEV-PROMPT"; tools.exclude = [ "bash" ];
            skills = [ { inline = { name = "hi"; text = "---\nname: hi\ndescription: Say hi.\n---\nHi.\n"; }; } ]; };
          rev = { role = "reviewer"; description = "reviews"; model = "other/m"; reportsTo = "boss"; prompt = "REV-PROMPT"; };
          rev2 = { role = "reviewer"; description = "reviews before rev"; model = "other/m"; reportsTo = "boss"; };
          plan = { role = "planner"; description = "plans"; model = "anthropic/m"; reportsTo = "boss"; };
          squat = { role = "implementer"; description = "has its name taken"; model = "anthropic/m"; reportsTo = "boss"; };
          ghoul = { role = "implementer"; description = "is made unhealthy"; model = "anthropic/m"; reportsTo = "boss"; };
          capped = { role = "implementer"; description = "has a tiny daily cost cap"; model = "anthropic/m"; reportsTo = "boss"; dailyCostCap = 0.0005; };
          spender = { role = "implementer"; description = "has a small daily cost cap, spent by sub-agents"; model = "anthropic/m"; reportsTo = "boss"; dailyCostCap = 0.005; subagent.enable = true; };
          timer = { role = "implementer"; description = "has a short Run timeout"; model = "anthropic/m"; reportsTo = "boss"; runTimeout = timeout; };
          nokey = { role = "implementer"; description = "its provider's key file is missing"; model = "gone/m"; reportsTo = "boss"; };
          badmodel = { role = "implementer"; description = "its model is not the provider's"; model = "anthropic/nope"; reportsTo = "boss"; };
        };
        systemd.services.ferromancer.environment = { FERRO_SWEEP_SECS = "2"; FERRO_ABORT_GRACE_SECS = "5"; }; # the checks' own timings, not a real Ferro's
        ferromancer.providers.anthropic.apiKeyFile = "/run/host-secrets/anthropic";
        ferromancer.providers.other.apiKeyFile = "/run/host-secrets/other";
        ferromancer.providers.gone.apiKeyFile = "/run/host-secrets/gone"; # never created
        ferromancer.webSearchKeyFile = "/run/host-secrets/websearch"; # the default `web_search` extension's Brave key (ticket 18)
        # The test's providers and models are made up, so Pi's real catalogue would call them unknown.
        ferromancer.pi.models = pkgs.writeText "models.json" (builtins.toJSON { anthropic = [ "m" ]; other = [ "m" ]; gone = [ "m" ]; });
        ferromancer.package = package;
        # Mimic the microVM: tmpfs root, one persistent state disk (vda, as there is no root disk).
        virtualisation.diskImage = null;
        virtualisation.emptyDiskImages = [ 1024 workspacesMiB ] ++ lib.optional (nixStoreMiB != null) nixStoreMiB; # vda: the state volume; vdb: the Workspaces volume, which a Run can fill (`workspaces` check); vdc: the Nix store volume, when asked for
        environment.systemPackages = [ pkgs.git pkgs.curl ];
        virtualisation.fileSystems."/state" = { device = "/dev/vda"; fsType = "ext4"; autoFormat = true; };
        virtualisation.fileSystems."/state/workspaces" = { device = "/dev/vdb"; fsType = "ext4"; autoFormat = true; };
        # The store overlay's upper layer and the Nix database on a disk, as microvm.nix's store volume has them (ticket 103): what root builds in
        # the store, and the database that knows it, both outlive a restart.
        virtualisation.writableStoreUseTmpfs = lib.mkIf (nixStoreMiB != null) false;
        virtualisation.fileSystems."/nix/.rw-store" = lib.mkIf (nixStoreMiB != null) { device = "/dev/vdc"; fsType = "ext4"; autoFormat = true; neededForBoot = true; };
      };
    };
    testScript = { nodes, ... }: ''
      ${header nodes}
      ${prelude}
      ${builtins.readFile ./boot-test/${name}.py}
    '';
  };
in
{
  # Boot, provisioning, Roles, branch protection, secrets, the sub-path and what survives a reboot. The one check that runs Gitea's real
  # JWT key generation (ticket 121), and so still tests ticket 109's fix.
  boot = mk "boot" { realJwtKey = true; };
  # The Run supervisor: Workspaces, isolation, the network, provider keys and the backend's systemd rights.
  runs = mk "runs" {
    net = true;
    extra.services.resolved.enable = true; # as in the microVM, where /etc/resolv.conf is resolved's stub, a file the Run's mask on /run/systemd hides
    header = nodes: ''
      prompts = ${builtins.toJSON (lib.genAttrs [ "base" "owner" "planner" "implementer" "reviewer" ] (n: builtins.readFile ./prompts/${n}.md))}

      fakehost_ip = "${nodes.fakehost.networking.primaryIPAddress}"
      outside_ip = "${internetIp}"
      lan_ip, allowed_ip, dns_ip = "${lanIps.blocked}", "${lanIps.allowed}", "${lanIps.dns}"
      outside_lan_ip = "${nodes.outside.networking.primaryIPAddress}"

      outside.wait_for_unit("http.service")
      fakehost.wait_for_unit("http.service")
    '';
  };
  # The webhook wake-up (ticket 31): a Run starts within seconds of an assignment or a review request and a new repo is protected at once, though the periodic sweep is minutes away;
  # a bad signature is refused, nginx does not publish the endpoint, and with the hook gone the periodic sweep still starts Runs.
  webhook = mk "webhook" {
    header = nodes: ''
      ferro_ip = "${nodes.ferro.networking.primaryIPAddress}"
    '';
    extra.systemd.services.ferromancer.environment.FERRO_SWEEP_SECS = lib.mkForce "600";
  };
  # Web auth, sessions and the Operator's UI APIs: the Run list and detail, live SSE, the cost cap and the Agent note.
  web = mk "web" { };
  # Conversations, streaming and the idle timeout.
  chat = mk "chat" { };
  # ask_operator questions, a Pi that ignores the abort, and Chat Runs not starving Task Runs.
  chat-questions = mk "chat-questions" { };
  # Rootless Podman in a Run: `docker build` and a compose stack, offline, the same published port in concurrent Runs, nothing left for the next Run.
  # Docker Hub pulls go through the guest's cache: a registry on the guest's loopback stands in for Docker Hub, and once it stops, Runs still pull from the cache.
  containers = mk "containers" {
    net = true;
    timeout = 60; # the stack is up well before it

    pi = containersScript;
    header = _: ''
      outside.wait_for_unit("http.service")
      fakehost.wait_for_unit("http.service")
      ferro.wait_for_open_port(5001)
      ferro.succeed("skopeo copy -q --dest-tls-verify=false docker-archive:${helloImage} docker://127.0.0.1:5001/library/ferro-hello:1")
    '';
    extra = {
      services.dockerRegistry.extraConfig = lib.mkForce { proxy.remoteurl = "http://127.0.0.1:5001"; };
      systemd.services.fake-docker-hub = {
        wantedBy = [ "multi-user.target" ];
        script = "${lib.getExe pkgs.distribution} serve ${pkgs.writeText "hub.yml" (builtins.toJSON { version = "0.1"; storage.filesystem.rootdirectory = "/var/lib/hub"; http.addr = "127.0.0.1:5001"; })}";
      };
      environment.systemPackages = [ pkgs.skopeo ];
    };
  };
  # Workspaces on a volume of their own: a Run writes more than /run could hold and builds an image of a gigabyte in many files (some owned by subuids); all of it is gone after the Run, however long that takes. A Run that fills the volume leaves Gitea and Postgres working.
  workspaces = mk "workspaces" {
    workspacesMiB = 4096; # the image, the build's container and the two copies of its layer that Podman stages in /var/tmp, on this volume, as it commits
    pi = pkgs.writeText "fake-pi-workspaces.json" (builtins.toJSON [ [
      { bash = "sh ${./boot-test/workspaces-pi.sh} ${pkgs.pkgsStatic.busybox}"; }
      { bash = "while [ -e /run/hold ]; do sleep 1; done"; }
    ] ]);
  };
  # Nix in a Run, offline (ticket 21): the daemon, the shared store and the daemon-wide substituters, a plain build and its reuse by a second Run,
  # fixed-output builds kept off the guest's services. Root using Nix directly (no daemon) keeps its path across a restart, on the store volume's
  # database (ticket 103). devenv and the GC beside a live Run are `nix-devenv`'s (ticket 118: most of this check's time was devenv evaluating
  # nixpkgs, single-threaded, so the two halves build in parallel).
  nix = mk "nix" {
    net = true;
    nixStoreMiB = 4096; # the store overlay on a disk, as in the microVM; sparse, and much of it is root's build and the database it must keep
    pi = pkgs.writeText "fake-pi-nix.json" (builtins.toJSON [ [ { bash = "sh ${./boot-test/nix-pi.sh} ${nixSample}"; } ] ]);
    header = nodes: ''
      outside_ip = "${internetIp}"
      outside.wait_for_unit("http.service")
      fakehost.wait_for_unit("http.service")
      nix_sample = "${nixSample}"
    '';
    extra.environment.systemPackages = [ pkgs.jq ];
  };
  # devenv in Runs, offline, and the GC beside one: `devenv shell` and `devenv test` off the store's own inputs, a GC that takes what nothing holds
  # and spares the profile a Run's Workspace links, and a later Run that finds that profile still valid, with its registration time, without a second
  # `devenv` evaluation. No `outside` node: devenv reaches nothing but the store.
  nix-devenv = mk "nix-devenv" {
    memoryMiB = 3072; # devenv evaluates nixpkgs
    nixStoreMiB = 4096; # the store overlay on a disk, as in the microVM; sparse, and devenv's build fills a good part of it
    pi = pkgs.writeText "fake-pi-nix.json" (builtins.toJSON [ [ { bash = "sh ${./boot-test/nix-pi.sh} ${nixSample}"; } ] ]);
    header = _: ''
      nix_sample = "${nixSample}"
    '';
    extra = { environment.systemPackages = [ pkgs.jq ]; environment.etc."ferro-nix-inputs".text = lib.concatMapStringsSep "\n" toString devenvInputs; };
  };
  # The shared Rust build cache (sccache): a crate one Run compiled is a hit in a Run on another pool user. No `outside` node: the sample has no dependencies.
  rust-cache = mk "rust-cache" {
    pi = pkgs.writeText "fake-pi-rust-cache.json" (builtins.toJSON [ [
      { bash = "sh ${./boot-test/rust-cache-pi.sh} ${./boot-test/rust-sample}"; }
      { bash = "while [ -e /run/hold ]; do sleep 1; done"; }
    ] ]);
    extra.environment.systemPackages = [ pkgs.cargo pkgs.rustc pkgs.jq ]; # in a real Ferro, from the repository's own nix or devenv shell
  };
  # Deprovisioning an Agent the config dropped: its account is disabled and its tokens revoked, its rows go, a same-named plain user stays,
  # and adding the name back reactivates the account with a new token. The test swaps in a config without two of them and restarts.
  deprovision = mk "deprovision" {
    extra.environment.systemPackages = [ pkgs.jq ];
  };
  # Recovery after the backend stops under live Runs (restart, SIGKILL): interrupted Runs, their units and Claims, the comment, Chat Runs, and `ferro-run start` never reusing a pool user under a live unit.
  recovery = mk "recovery" { };
}
