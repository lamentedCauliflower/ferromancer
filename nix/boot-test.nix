# The boot test, split into themed checks that each start from a fresh VM (`.#checks.<system>.<name>`): the same
# `ferro` node and Agents, the same Python prelude (./boot-test/prelude.py) and one script per check (./boot-test/<name>.py).
{ self, pkgs }:
let
  inherit (pkgs) lib;
  package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
  # A reviewer's Task Run (the pull request #2 of the repo it was seeded from, checked out at its head): approve, then merge.
  # `rev2` plays a reviewer that is told others follow it, and tries to merge anyway: Gitea refuses (405 "There are
  # official review requests", ticket 79). Gitea also answers a merge with 405 "Please try again later" while it
  # re-checks mergeability after a push or a rule change (ticket 71), so retry on that message only.
  review = ''
    echo "head=$(git rev-parse HEAD)"
    echo "file=$(cat pr.txt)"
    [ -e pwned ] && echo pwned=yes || echo pwned=no
    # rw2: two reviewers in series (rev2 is asked first) working by the code-review skill's own command blocks, run as they stand in its SKILL.md. rev2 asks for changes until
    # fix1.txt is there, then tries to push a small fix of its own (Gitea refuses: a reviewer reads code only), approves, and tries a merge anyway (Gitea refuses: rev still has to review). rev asks for changes until fix2.txt
    # is there, then approves and merges. The request for changes is the skill's approve command with its other flag.
    if [ "$repo" = ferro/rw2 ]; then
      rblk() { awk -v n="$1" '/^```sh$/{b="";f=1;next} /^```$/{if(f&&index(b,n)){printf "%s",b;exit};f=0;next} f{b=b $0 "\n"}' ${./skills/code-review/SKILL.md}; }
      cr() { REPO=$repo N=2 TICKET=1 bash -ec "$(rblk "$1")"; }
      me=$(git config user.name)
      cr 'TICKET=$(' | grep -x 'ticket #1' && cr 'LAST=$(' && cr 'gt pr diff' | grep -m1 '^diff --git'
      if { [ "$me" = rev2 ] && [ ! -e fix1.txt ]; } || { [ "$me" = rev ] && [ ! -e fix2.txt ]; }; then
        REPO=$repo N=2 bash -ec "$(rblk '--approve' | sed 's/--approve/--request-changes/')" && echo requested-changes
      elif [ "$me" = rev2 ]; then
        # A commit on the reviewed head, pushed without moving HEAD (the merge pins it).
        tidy=$(git -c user.email=rev2@localhost commit-tree -p HEAD -m tidy 'HEAD^{tree}')
        git push -q origin "$tidy:refs/heads/feat" 2>/dev/null || echo push-refused
        cr '--approve' && cr 'gt pr merge'
      else
        cr '--approve' && cr 'gt pr merge'
      fi
      exit 0
    fi
    api=http://127.0.0.1:3000/api/v1/repos/$repo/pulls/2
    # In rw the first review asks for changes (the branch has no fixed.txt yet, the Rework adds it); the next approves. In cap and capo every review asks for changes.
    if [ "$repo" = ferro/cap ] || [ "$repo" = ferro/capo ] || { [ "$repo" = ferro/rw ] && [ ! -e fixed.txt ]; }; then
      curl -sf -H "$h" -H 'Content-Type: application/json' $api/reviews -d '{"event":"REQUEST_CHANGES","body":"add fixed.txt"}' >/dev/null && echo requested-changes
      exit 0
    fi
    curl -sf -H "$h" -H 'Content-Type: application/json' $api/reviews -d '{"event":"APPROVED"}' >/dev/null
    res=$(mktemp)
    for i in $(seq 60); do
      code=$(curl -s -o $res -w '%{http_code}' -H "$h" -H 'Content-Type: application/json' $api/merge -d '{"Do":"merge"}')
      msg=$(sed -n 's/.*"message":"\([^"]*\)".*/\1/p' $res)
      [ "$msg" = "Please try again later" ] || break
      sleep 1
    done
    echo "merge=$code''${msg:+ $msg}"
  '';
  # A Task Run only (cwd is the seeded clone): act in it as the Agent, comment, and close the issue, since nothing else
  # stops the next sweep from starting another Run. The reviewer (`rev`) reviews instead.
  taskRun = ''
    [ -d .git ] || exit 0
    echo "remote=$(git remote get-url origin)"
    echo "branch=$(git rev-parse --abbrev-ref HEAD)"
    tok=$GITEA_TOKEN
    repo=$(git remote get-url origin | sed 's|.*/\(ferro/.*\)\.git|\1|')
    h="Authorization: token $tok"
    if [ "$(git config user.name)" = rev ] || [ "$(git config user.name)" = rev2 ]; then
      ${review}
      exit 0
    fi
    # The implement skill's command block that has $1 in it, as it stands in its SKILL.md.
    blk() { awk -v n="$1" '/^```sh$/{b="";f=1;next} /^```$/{if(f&&index(b,n)){printf "%s",b;exit};f=0;next} f{b=b $0 "\n"}' ${./skills/implement/SKILL.md}; }
    case "$repo" in ferro/queue*) exit 0;; esac  # the `caps` check's repos: the Run only has to exist, and to be held while /run/hold does
    if [ "$repo" = ferro/rw ] || [ "$repo" = ferro/rw2 ]; then  # a Rework: the detached head gets the fix, pushed to the pull request's branch, and the skill's own commands ask the reviewer again (rw2: the first Rework's fix1.txt, then fix2.txt)
      f=fixed.txt; [ "$repo" != ferro/rw2 ] || { f=fix1.txt; [ ! -e fix1.txt ] || f=fix2.txt; }
      echo fixed > $f && git add $f && git commit -qm fix && git push -q origin HEAD:feat \
        && REPO=$repo N=2 bash -ec "$(blk 'AGAIN=$(')
      echo again=\$AGAIN; echo pending=\$PENDING" && echo reworked
      exit 0
    fi
    if [ "$repo" = ferro/cap ] || [ "$repo" = ferro/capo ]; then  # (capo: the owner's pull request) a Rework that changes nothing but the head, and asks the reviewer again
      git commit -q --allow-empty -m again && git push -q origin HEAD:feat \
        && curl -sf -H "$h" -H 'Content-Type: application/json' http://127.0.0.1:3000/api/v1/repos/$repo/pulls/2/requested_reviewers -d '{"reviewers":["rev"]}' >/dev/null && echo reworked
      exit 0
    fi
    if [ "$repo" = ferro/quiet ]; then  # only comments on its own issue, which stays open
      curl -sf -H "$h" -H 'Content-Type: application/json' http://127.0.0.1:3000/api/v1/repos/$repo/issues/1/comments -d '{"body":"looked at it"}' >/dev/null
      exit 0
    fi
    if [ "$repo" = ferro/gtr ]; then  # `gt` as the Agent on the Run's loopback, then the same search of the home that must not find the token; closes its issue last
      echo "path=$(command -v gt)"
      echo "login=$(gt api user --jq .login)"
      echo "issues=$(gt issue list --repo $repo --json number)"
      echo "html-url=$(gt api repos/$repo --jq .html_url)"  # the root URL, as Gitea hands it out
      echo "clone-url=$(gt repo view $repo --json clone_url --jq .clone_url)"
      git clone -q "$(gt repo view $repo --json clone_url --jq .clone_url)" /tmp/c && echo "cloned=$(git -C /tmp/c rev-parse --abbrev-ref HEAD)"  # git reaches the root URL on the loopback (insteadOf)
      echo "gt-clone=$(gt repo clone $repo /tmp/g 2>&1 | grep -c 'does not match the selected instance')"  # documented: gt itself cannot
      echo "token-files=$(printf %s "$GITEA_TOKEN" | grep -rlaF -f - $HOME | wc -l) control-files=$(printf %s "$(git config user.name)" | grep -rlaF -f - $HOME | wc -l)"
      gt issue close 1 --repo $repo >/dev/null && echo gt-done
      exit 0
    fi
    echo hello > fake.txt && git checkout -q -b fake-work && git add fake.txt && git commit -qm fake && git push -q origin fake-work
    api=http://127.0.0.1:3000/api/v1/repos/ferro/r2/issues/2
    curl -sf -H "$h" -H 'Content-Type: application/json' $api/comments -d '{"body":"fake pi was here"}'
    curl -sf -H "$h" -H 'Content-Type: application/json' -X PATCH $api -d '{"state":"closed"}'
  '';
  py = "${pkgs.python3}/bin/python3";
  # A fixed OAuth2 JWT signing key for the check nodes (ticket 121): the guest's preStart finds a whole key and skips its 4096-bit RSA
  # generation, which every fresh VM paid 1.2 s for. Not a secret: the checks sign throwaway tokens in throwaway VMs, and `sweep` still runs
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
      ${lib.optionalString net ''echo "internet=$(curl -s -m 5 http://outside:8000/)"''}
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
    { bash = ''ls $PI_CODING_AGENT_DIR/skills; cat $PI_CODING_AGENT_DIR/skills/hi/SKILL.md 2>/dev/null; true''; }
  ] ]);
  prelude = builtins.readFile ./boot-test/prelude.py;
  # Stand in for the internet and the hypervisor's host: machines outside the guest, one a Run must reach, one it must not.
  webNode = body: { pkgs, ... }: {
    networking.firewall.allowedTCPPorts = [ 8000 ];
    systemd.services.http = {
      wantedBy = [ "multi-user.target" ];
      script = "${pkgs.python3}/bin/python3 -m http.server 8000 -d ${pkgs.writeTextDir "index.html" body}";
    };
    environment.systemPackages = [ pkgs.curl ];
  };
  # The `nix` check's sample repository (a Run's copy of it is its home's `repo`): a derivation that records when it was built, a fixed-output
  # derivation fetching a URL (hashed as the outside node's page), and a devenv whose inputs are the store's, not GitHub's.
  nixSample = pkgs.linkFarm "ferro-nix-sample" {
    # The tools are imported with `storePath`, so the derivations have them as inputs (a path read from a file has no context).
    "default.nix" = pkgs.writeText "default.nix" ''
      let sp = builtins.storePath; in
      derivation { name = "ferro-sample"; system = builtins.currentSystem; builder = "''${sp "${pkgs.bash}"}/bin/bash"; args = [ "-c" "''${sp "${pkgs.coreutils}"}/bin/date +%s%N > $out" ]; }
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
  # The `flow` check's fake Pi script: every Run plays the same one, which does what its Agent (git's user.name) would at this point.
  flowScript = pkgs.writeText "fake-pi-flow.json" (builtins.toJSON [ [ { bash = "${py} ${./boot-test/flow-pi.py} ${./skills/to-spec/SKILL.md} ${./skills/to-tickets/SKILL.md} ${./skills/implement/SKILL.md} ${./skills/code-review/SKILL.md}"; } ] ]);
  # The `containers` check's fake Pi script: every Run builds an image and brings a compose stack up (./boot-test/containers-pi.sh), waits while /run/hold exists, and answers once more.
  containersScript = pkgs.writeText "fake-pi-containers.json" (builtins.toJSON [ [
    { bash = "sh ${./boot-test/containers-pi.sh} ${pkgs.pkgsStatic.busybox}"; }
    { bash = "while [ -e /run/hold ]; do sleep 1; done"; }
    { bash = "echo web=$(curl -s -m 3 http://127.0.0.1:8080/)"; }
  ] ]);
  # `realJwtKey` keeps the guest's own 4096-bit key generation for that check (ticket 121); the others get a fixed test key.
  # `net` adds those two machines (and blocks the second from the Runs); `header` is Python that runs before the prelude;
  # `only` keeps just those Agents; `pi` is the fake Pi script; `timeout` is the Run timeout of the Agent `timer`, in seconds; `workspacesMiB` sizes the Workspaces volume;
  # `memoryMiB` is the node's RAM (the default is the test driver's); `nixStoreMiB` puts the store overlay on a disk of its own, as the microVM does;
  # `extra` is more NixOS config for the node.
  mk = name: { net ? false, header ? (_: ""), only ? null, pi ? script net, timeout ? 20, workspacesMiB ? 1024, memoryMiB ? null, nixStoreMiB ? null, extra ? { }, realJwtKey ? false }: pkgs.testers.runNixOSTest {
    name = "ferro-${name}";
    nodes = lib.optionalAttrs net {
      outside = webNode "hello-internet";
      fakehost = webNode "hello-host";
    } // {
      ferro = { nodes, ... }: {
        imports = [ self.nixosModules.guest extra ];
        virtualisation.memorySize = lib.mkIf (memoryMiB != null) memoryMiB;
        # The test driver gives a node one vCPU. Two cost the full suite nothing (495 s either way); four made it ~15 % slower on
        # this 16-core machine, which the checks' concurrency oversubscribes (ticket 112).
        virtualisation.cores = 2;
        ferromancer.runBlockedAddresses = lib.optional net nodes.fakehost.networking.primaryIPAddress;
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
        ferromancer.agents = lib.filterAttrs (n: _: only == null || lib.elem n only) {
          boss = { role = "owner"; description = "owns"; model = "anthropic/m"; chat.enable = true; };
          dev = { role = "implementer"; description = "builds"; model = "anthropic/m"; reportsTo = "boss"; thinking = "high"; prompt = "DEV-PROMPT"; tools.exclude = [ "bash" ];
            skills = [ { builtin = "ferro-placeholder"; } { inline = { name = "hi"; text = "---\nname: hi\ndescription: Say hi.\n---\nHi.\n"; }; } ]; };
          rev = { role = "reviewer"; description = "reviews"; model = "other/m"; reportsTo = "boss"; prompt = "REV-PROMPT"; };
          rev2 = { role = "reviewer"; description = "reviews before rev"; model = "other/m"; reportsTo = "boss"; };
          plan = { role = "planner"; description = "plans"; model = "anthropic/m"; reportsTo = "boss"; };
          squat = { role = "implementer"; description = "has its name taken"; model = "anthropic/m"; reportsTo = "boss"; };
          ghoul = { role = "implementer"; description = "is made unhealthy"; model = "anthropic/m"; reportsTo = "boss"; };
          capped = { role = "implementer"; description = "has a tiny daily cost cap"; model = "anthropic/m"; reportsTo = "boss"; dailyCostCap = 0.0005; };
          spender = { role = "implementer"; description = "has a small daily cost cap, spent by sub-agents"; model = "anthropic/m"; reportsTo = "boss"; dailyCostCap = 0.005; };
          timer = { role = "implementer"; description = "has a short Run timeout"; model = "anthropic/m"; reportsTo = "boss"; runTimeout = timeout; };
          nokey = { role = "implementer"; description = "its provider's key file is missing"; model = "gone/m"; reportsTo = "boss"; };
          badmodel = { role = "implementer"; description = "its model is not the provider's"; model = "anthropic/nope"; reportsTo = "boss"; };
        };
        systemd.services.ferromancer.environment.FERRO_SWEEP_SECS = "2";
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
  # Boot, provisioning, Roles, branch protection, secrets, the sub-path and what survives a reboot.
  boot = mk "boot" { };
  # The Run supervisor: Workspaces, isolation, the network, provider keys and the backend's systemd rights.
  runs = mk "runs" {
    net = true;
    extra.services.resolved.enable = true; # as in the microVM, where /etc/resolv.conf is resolved's stub, a file the Run's mask on /run/systemd hides
    header = nodes: ''
      prompts = ${builtins.toJSON (lib.genAttrs [ "base" "owner" "planner" "implementer" "reviewer" ] (n: builtins.readFile ./prompts/${n}.md))}

      fakehost_ip = "${nodes.fakehost.networking.primaryIPAddress}"
      outside_ip = "${nodes.outside.networking.primaryIPAddress}"

      outside.wait_for_unit("http.service")
      fakehost.wait_for_unit("http.service")
    '';
  };
  # The sweep: claims, parking, a repo that cannot be read, multiple assignees and the no-progress rule.
  sweep = mk "sweep" { realJwtKey = true; };
  # The webhook wake-up (ticket 31): a Run starts within seconds of an assignment or a review request and a new repo is protected at once, though the periodic sweep is minutes away;
  # a bad signature is refused, nginx does not publish the endpoint, and with the hook gone the periodic sweep still starts Runs.
  webhook = mk "webhook" {
    header = nodes: ''
      ferro_ip = "${nodes.ferro.networking.primaryIPAddress}"
    '';
    extra.systemd.services.ferromancer.environment.FERRO_SWEEP_SECS = lib.mkForce "600";
  };
  # The concurrency caps (ticket 33): five Runnable items with a global cap of two never run more than two at once and start oldest first; an Agent with a cap of one never has two Runs.
  # `solo` is chatable, for ticket 98: an idle Chat Run must yield its only slot to a Task Run.
  caps = mk "caps" {
    extra.ferromancer.agents.solo = { role = "implementer"; description = "may have one Run at a time"; model = "anthropic/m"; reportsTo = "boss"; maxConcurrentRuns = 1; chat.enable = true; };
  };
  # The review trigger, reviewers in series, Rework (through two reviewers too, with a reviewer that pushes) and merge.
  review = mk "review" { };
  # The Rework cap, for an implementer's and an owner's pull request.
  rework-cap = mk "rework-cap" { };
  # Web auth, sessions and the Operator's UI APIs: the Run list and detail, live SSE, the cost cap and the Agent page.
  web = mk "web" { };
  # Conversations, streaming and the idle timeout.
  chat = mk "chat" { };
  # ask_operator questions, a Pi that ignores the abort, and Chat Runs not starving Task Runs.
  chat-questions = mk "chat-questions" { };
  # Rootless Podman in a Run: `docker build` and a compose stack, offline, the same published port in concurrent Runs, nothing left for the next Run.
  containers = mk "containers" {
    net = true;
    timeout = 60; # the stack is up well before it

    pi = containersScript;
    header = _: ''
      outside.wait_for_unit("http.service")
      fakehost.wait_for_unit("http.service")
    '';
  };
  # Workspaces on a volume of their own: a Run writes more than /run could hold and builds an image of a gigabyte in many files (some owned by subuids); all of it is gone after the Run, however long that takes. A Run that fills the volume leaves Gitea and Postgres working.
  workspaces = mk "workspaces" {
    workspacesMiB = 2048;
    pi = pkgs.writeText "fake-pi-workspaces.json" (builtins.toJSON [ [
      { bash = "sh ${./boot-test/workspaces-pi.sh} ${pkgs.pkgsStatic.busybox}"; }
      { bash = "while [ -e /run/hold ]; do sleep 1; done"; }
    ] ]);
  };
  # Nix and devenv in a Run, offline: the daemon, the shared store, the substituters, reuse by a second Run, and the GC with a Run alive. Root using Nix
  # directly (no daemon) keeps its path across a restart, on the store volume's database (ticket 103).
  nix = mk "nix" {
    net = true;
    memoryMiB = 3072; # devenv evaluates nixpkgs
    nixStoreMiB = 4096; # the store overlay on a disk, as in the microVM; sparse, and devenv's build fills a good part of it
    pi = pkgs.writeText "fake-pi-nix.json" (builtins.toJSON [ [ { bash = "sh ${./boot-test/nix-pi.sh} ${nixSample}"; } ] ]);
    header = nodes: ''
      outside_ip = "${nodes.outside.networking.primaryIPAddress}"
      outside.wait_for_unit("http.service")
      fakehost.wait_for_unit("http.service")
      nix_sample = "${nixSample}"
    '';
    extra = { environment.systemPackages = [ pkgs.jq ]; environment.etc."ferro-nix-inputs".text = lib.concatMapStringsSep "\n" toString devenvInputs; };
  };
  # Deprovisioning an Agent the config dropped: its account is disabled and its tokens revoked, its rows go, a same-named plain user stays,
  # and adding the name back reactivates the account with a new token. The test swaps in a config without two of them and restarts.
  deprovision = mk "deprovision" {
    extra.environment.systemPackages = [ pkgs.jq ];
  };
  # Recovery after the backend stops under live Runs (restart, SIGKILL): interrupted Runs, their units and Claims, the comment, Chat Runs, and `ferro-run start` never reusing a pool user under a live unit.
  recovery = mk "recovery" { };
  # The whole delivery flow, from a Ferro with one Agent per Role: PRD, blocked tickets, pull requests, reviews, merges, back to the planner.
  flow = mk "flow" { only = [ "boss" "plan" "dev" "rev" ]; pi = flowScript; };
}
