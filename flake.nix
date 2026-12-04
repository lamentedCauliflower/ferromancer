{
  description = "Ferromancer: a focused code factory in a NixOS microVM";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    microvm = {
      url = "github:microvm-nix/microvm.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane"; # the package: one derivation for the dependencies, one for this crate (nix/package.nix)
  };

  outputs = { self, nixpkgs, microvm, crane }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      lib = nixpkgs.lib;
      ferromancer = pkgs.callPackage ./nix/package.nix { craneLib = crane.mkLib pkgs; };
      nixos = modules: nixpkgs.lib.nixosSystem {
        inherit system;
        modules = [ self.nixosModules.default ] ++ modules;
      };
      # A host with the required options only. `address` has no default (ticket 66): a localhost one would put unusable clone URLs into Gitea.
      hostBase = {
        services.ferromancer = {
          enable = true;
          address = "localhost";
          operator = { username = "op"; email = "op@example.com"; passwordFile = "/run/secrets/op"; };
        };
        boot.loader.grub.enable = false;
        fileSystems."/" = { device = "none"; fsType = "tmpfs"; };
        system.stateVersion = "26.05";
      };
      hostWith = extra: nixos [ extra hostBase { services.ferromancer.providers.anthropic.apiKeyFile = "/run/secrets/anthropic"; } ];
      host = hostWith { };
      # The unprivileged dev runner (ticket 102), and the app that boots it: `nix run .#dev-vm -- --dir DIR --secrets DIR`.
      # `extra` is the Operator's own module (ticket 105), merged over the dev host.
      devHost = extra: nixos [ ./nix/dev-vm-host.nix extra ];
      # The default dev guest, evaluated once: the app and the e2e host share it (and so its runner), which keeps a whole
      # guest system's evaluation from happening twice (ticket 119).
      devHostDefault = devHost { };
      devGuest = devHostDefault.config.microvm.vms.ferro.config.config;
      devVmOn = guest: pkgs.callPackage ./nix/dev-vm.nix {
        runner = guest.microvm.declaredRunner;
        virtiofsd = guest.microvm.virtiofsd.package;
        # The share the app serves itself: its socket is the name the runner's qemu connects to.
        share = lib.findFirst (s: s.tag == "secrets") (throw "the dev Ferro has no secrets share") guest.microvm.shares;
      };
      devVmFor = extra:
        let
          host = devHost extra;
          failed = lib.concatStringsSep "; " (map (a: a.message) (lib.filter (a: !a.assertion) host.config.assertions));
        in
        # The app boots only the guest, so nothing else would evaluate the host's `config.assertions`: a secret path outside `secretsDir` (docs/dev-vm.md) would
        # never be refused (ticket 135). The `assertions` check forces them for this repo's own two hosts; this one for the caller's config.
        assert lib.assertMsg (failed == "") "the dev VM's host config has a failing assertion: ${failed}";
        devVmOn host.config.microvm.vms.ferro.config.config;
      devVm = devVmOn devGuest;
      # The host-to-Ferro end-to-end test (ticket 64): boots that dev VM and checks it from the host, by a script.
      e2eHost = pkgs.writeShellApplication {
        name = "ferromancer-e2e-host";
        runtimeInputs = [ pkgs.curl pkgs.git pkgs.jq pkgs.nftables pkgs.util-linux pkgs.procps pkgs.getent pkgs.iproute2 pkgs.python3 ];
        text = let services = devHostDefault.config.systemd.services; in ''
          devVm=${lib.getExe devVm}
          shutdown=${lib.getExe' devGuest.microvm.declaredRunner "microvm-shutdown"}
          # The host module's own rule file (ticket 138), off its unit's `nft -f <file>`, and the qemu user it names.
          hostRules=${lib.last (lib.splitString " " services.ferromancer-host-firewall.serviceConfig.ExecStart)}
          qemuUser=${services."microvm@".serviceConfig.User}
          ${builtins.readFile ./nix/e2e-host.sh}
        '';
      };
      # Messages of the failed assertions of a host built by `hostFor` (hostWith, or devHost) with `extra` config on top (and at
      # least the required options). Read off the internal `services.ferromancer.assertions`, never `config.assertions`: that one
      # forces every NixOS module's assertions to evaluate, and the checks run a case at a time (ticket 119).
      failuresOf = hostFor: extra: lib.concatStringsSep "\n"
        (map (a: a.message) (lib.filter (a: !a.assertion) (hostFor extra).config.services.ferromancer.assertions));
      failures = failuresOf hostWith;
      agent = { role = "implementer"; description = "d"; model = "anthropic/m"; };
      # The options reference (docs/options.md): `services.ferromancer.*` only, never the guest's internal `ferromancer.*`.
      # Declarations are dropped: they print store paths, which differ on every change.
      optionsDoc = (pkgs.nixosOptionsDoc {
        options = host.options.services.ferromancer;
        transformOptions = o: o // { declarations = [ ]; };
      }).optionsCommonMark;
      regenerate = "nix run .#options-doc";
    in
    {
      # Import on the host and set `services.ferromancer.enable = true`.
      nixosModules.default = import ./nix/host.nix { inherit self microvm; };
      # What runs inside the Ferro VM; also the node under test.
      nixosModules.guest = ./nix/guest.nix;

      # `ferromancer.lib.x86_64-linux.devVm ./my-ferro.nix` (ticket 105): the dev VM app with the Operator's own providers and
      # Agents, declared in a file outside this repo; its secret file names sit under the dev host's `/secrets` placeholder.
      lib.${system}.devVm = devVmFor;

      packages.${system} = {
        default = ferromancer;
        dev-vm = devVm;
        e2e-host = e2eHost;
      };
      apps.${system} = {
        dev-vm = {
          type = "app";
          program = lib.getExe devVm;
          meta.description = "Boot a Ferro as an ordinary user (needs /dev/kvm)";
        };
        options-doc = {
          type = "app";
          program = lib.getExe (pkgs.writeShellApplication {
            name = "options-doc";
            runtimeInputs = [ pkgs.git ];
            text = ''
              root=$(git rev-parse --show-toplevel 2>/dev/null) && [ -f "$root/nix/host.nix" ] && [ -d "$root/docs" ] ||
                { echo "options-doc: run it inside a Ferromancer checkout (no nix/host.nix and docs/ at the repository root)" >&2; exit 1; }
              install -m 0644 ${optionsDoc} "$root/docs/options.md"
            '';
          });
          meta.description = "Regenerate docs/options.md from the host module";
        };
        e2e-host = {
          type = "app";
          program = lib.getExe e2eHost;
          meta.description = "Boot a Ferro with the dev VM and check it from the host (needs /dev/kvm)";
        };
      };

      # boot, runs, webhook, web, chat, chat-questions, containers, workspaces, nix, nix-devenv, rust-cache, deprovision and recovery: the VM test, split into themed checks (nix/boot-test.nix).
      # The logic checks (sweep, review, rework-cap, caps and flow) run as Rust tests against a real Gitea instead of a VM (src/testgitea.rs).
      checks.${system} = import ./nix/boot-test.nix { inherit self pkgs; } // {
        # docs/options.md is what the host module generates now; a changed option or description fails this until it is regenerated.
        options-doc = pkgs.runCommand "options-doc" { } ''
          diff -u ${./docs/options.md} ${optionsDoc} || { echo "docs/options.md is stale: run \`${regenerate}\` and commit it" >&2; exit 1; }
          touch $out
        '';
        # The unit tests (ticket 111): their own check, against the package's cached dependencies, so no VM check waits for them.
        cargo-test = ferromancer.cargoTest;
        # Builds the real microVM runner from a host config with the required options only and non-default `vm` sizes (ticket 66),
        # which must reach the guest's microvm options and so qemu's `-smp` and `-m`.
        runner =
          let
            sized = hostWith {
              services.ferromancer.vm = { vcpu = 3; memory = 3072; };
              # This runner is built and measured, never booted for real: plain lz4 makes the store disk in 7 s where
              # microvm.nix's default flags take 34 s, for a 17 % bigger image (ticket 112). The dev VM has the same flags.
              microvm.vms.ferro.config.microvm.storeDiskErofsFlags = [ "-zlz4" ];
            };
            guest = sized.config.microvm.vms.ferro.config.config;
          in
          assert lib.assertMsg (guest.microvm.vcpu == 3 && guest.microvm.mem == 3072)
            "services.ferromancer.vm must reach the microVM (got ${toString guest.microvm.vcpu} vCPU, ${toString guest.microvm.mem} MiB)";
          guest.microvm.declaredRunner;
        # The `vm` options and the required address (ticket 66): the spec defaults are 4 vCPU and 8 GiB, exactly 2048 MiB is
        # refused with the qemu hang named, and a host that leaves `address` out does not evaluate at all.
        vm-options =
          let
            guest = host.config.microvm.vms.ferro.config.config;
            # The same host with nothing but the required options, minus `address`.
            noAddress = nixos [{
              services.ferromancer = {
                enable = true;
                operator = { username = "op"; email = "op@example.com"; passwordFile = "/run/secrets/op"; };
              };
              boot.loader.grub.enable = false;
              fileSystems."/" = { device = "none"; fsType = "tmpfs"; };
              system.stateVersion = "26.05";
            }];
          in
          assert lib.assertMsg (guest.microvm.vcpu == 4 && guest.microvm.mem == 8192) "the default vm size must be 4 vCPU and 8192 MiB";
          assert lib.assertMsg (guest.ferromancer.rootUrl == "http://localhost/gitea/") "the address must reach Gitea's ROOT_URL";
          # A build collects garbage first when under a tenth of the 20 GiB store volume is free, until a quarter is.
          assert lib.assertMsg (guest.nix.settings.min-free == 2147483648 && guest.nix.settings.max-free == 5368709120)
            "the store volume must trigger garbage collection when low (got min-free ${toString guest.nix.settings.min-free or null})";
          assert lib.assertMsg (lib.hasInfix "qemu hangs" (failures { services.ferromancer.vm.memory = 2048; }))
            "2048 MiB must be refused with the qemu hang named:\n${failures { services.ferromancer.vm.memory = 2048; }}";
          assert lib.assertMsg (failures { services.ferromancer.vm.memory = 2047; } == "") "2047 MiB must be accepted";
          assert lib.assertMsg (!(builtins.tryEval (noAddress.config.microvm.vms.ferro.config.config.ferromancer.rootUrl)).success)
            "a host without services.ferromancer.address must not evaluate";
          pkgs.runCommand "vm-options" { } "touch $out";
        # The unprivileged dev runner builds (booting it needs KVM and real time, which a build sandbox has not).
        dev-vm = devVm;
        # The same app with the Operator's own config on top (ticket 105): the example in this repo, one Agent on DeepSeek.
        dev-vm-example = devVmFor ./nix/dev-vm-example.nix;
        # Secret file names in that config are names under the dev host's `/secrets` placeholder (the app's `--secrets` directory):
        # a store path or any other path is refused at eval, so no secret and no store path can be slipped in (ticket 105).
        dev-vm-secret-paths =
          let
            failures = failuresOf devHost;
            refused = extra: lib.hasInfix "must be inside" (failures extra);
          in
          assert lib.assertMsg (failures ./nix/dev-vm-example.nix == "")
            "the example config must be valid:
${failures ./nix/dev-vm-example.nix}";
          assert lib.assertMsg (refused { services.ferromancer.providers.deepseek.apiKeyFile = "${./nix/dev-vm-example.nix}"; })
            "a provider key that is a store path must be refused";
          assert lib.assertMsg (refused { services.ferromancer.webSearch.apiKeyFile = "brave"; })
            "a secret file name outside the placeholder must be refused";
          pkgs.runCommand "dev-vm-secret-paths" { } "touch $out";
        # A valid host's whole `config.assertions`, every module's: microvm.nix's, NixOS's and Ferromancer's (ticket 135 restores what ticket 119's
        # narrower `services.ferromancer.assertions` gave up for the checks above). The default host, and the dev host the example config makes, which
        # is what the dev VM boots: a false assertion in either fails the eval here.
        assertions =
          let
            fails = list: lib.concatStringsSep "; " (map (a: a.message) (lib.filter (a: !a.assertion) list));
            default = fails host.config.assertions;
            example = fails (devHost ./nix/dev-vm-example.nix).config.assertions;
            # The Config Mirror of a host that sets every value away from its default (ticket docs/03: what a Run reads of its Ferro).
            sample = hostWith { services.ferromancer = {
              webSearch.apiKeyFile = "/run/secrets/brave";
              org = "acme"; port = 8080; runRetentionDays = 7;
              vm = { maxConcurrentRuns = 3; chatIdleSeconds = 600; stateSize = 11; workspacesSize = 41; nixStoreSize = 21; };
              agents.capped = agent // { title = "Lead planner"; thinking = "high"; dailyCostCap = 2.5; runTimeout = 600; maxConcurrentRuns = 2; chat.enable = true; };
              agents.loose = agent // { dailyCostCap = null; };
              merger = "loose";
            }; };
            inherit (sample.config.microvm.vms.ferro.config.config.ferromancer) mirror;
            # Every secret path, as the host names it and as the guest does (/run/host-secrets), and the directory itself.
            secretPaths = let c = sample.config.services.ferromancer; in
              [ c.secretsDir "/run/host-secrets" ] ++ lib.concatMap (p: [ p (lib.replaceStrings [ c.secretsDir ] [ "/run/host-secrets" ] p) ])
                ([ c.operator.passwordFile c.webSearch.apiKeyFile ] ++ lib.mapAttrsToList (_: p: p.apiKeyFile) c.providers);
            has = file: lib.all (needle: lib.assertMsg (lib.hasInfix needle mirror.${file}) "${file} lacks '${needle}':\n${mirror.${file}}");
            mirrorChecks =
              has "AGENTS.md" [ "[ENVIRONMENT.md](ENVIRONMENT.md)" ]
              && has "ENVIRONMENT.md" [
                "- Gitea root URL: http://localhost:8080/gitea/" "- Org: acme" "- Concurrent Runs: 3" "- Chat idle time: 600 seconds"
                "- Transcript retention: 7 days" "- State volume: 11 GiB" "- Workspaces volume: 41 GiB" "- Nix store volume: 21 GiB"
                "- Merger: loose."
              ]
              && has "agents/capped.md" [
                "- Title: Lead planner" "- Model: anthropic/m" "- Thinking: high" "- Daily cost cap: 2.5 USD" "- Run timeout: 600 seconds"
                "- Concurrency: 2 Runs of this Agent" "- Chat: yes" "- Merger: no"
              ]
              && has "agents/loose.md" [
                "- Title: none" "- Thinking: Pi's default" "- Daily cost cap: none" "- Run timeout: 7200 seconds"
                "- Concurrency: none of its own, only the global cap of 3 Runs" "- Chat: no" "- Merger: yes, you resolve"
              ]
              && lib.all (f: lib.all (p: lib.assertMsg (!lib.hasInfix p mirror.${f}) "${f} holds the secret path ${p}") secretPaths) (lib.attrNames mirror);
            # The install guide's snippets (docs/install.md, ticket docs/06): its flake and Ferro module, evaluated as a host.
            # sops-nix is an input of the Operator's flake, never of this one, so a minimal stand-in declares the options the
            # snippet sets (names and defaults as in sops-nix's modules/sops/default.nix) and the `sops-nix` input offers it.
            sopsStub = { lib, ... }: {
              options.sops.age.keyFile = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
              options.sops.defaultSopsFile = lib.mkOption { type = lib.types.path; };
              options.sops.secrets = lib.mkOption {
                default = { };
                type = lib.types.attrsOf (lib.types.submodule ({ name, ... }: {
                  options.sopsFile = lib.mkOption { type = lib.types.nullOr lib.types.path; default = null; };
                  options.path = lib.mkOption { type = lib.types.str; default = "/run/secrets/${name}"; };
                  options.mode = lib.mkOption { type = lib.types.str; default = "0400"; };
                  options.owner = lib.mkOption { type = lib.types.nullOr lib.types.str; default = null; };
                }));
              };
            };
            # The Agents guide's snippets (docs/agents.md, ticket docs/07): each file is a module that stands alone, declaring its own
            # providers, so each is evaluated as a host of its own. Together they must show every Role and an endpoint of its own.
            agentsDir = ./nix/examples/agents;
            agentFiles = [ "roles.nix" "custom-endpoint.nix" "skills-and-tools.nix" ];
            agentHosts = lib.genAttrs agentFiles (f: nixos [ hostBase (agentsDir + "/${f}") ]);
            agentFailures = lib.concatMap (f: map (a: "${f}: ${a.message}") (lib.filter (a: !a.assertion) agentHosts.${f}.config.assertions)) agentFiles;
            agentCfgs = map (f: agentHosts.${f}.config.services.ferromancer) agentFiles;
            agentRoles = lib.sort (a: b: a < b) (lib.unique (lib.concatMap (c: lib.mapAttrsToList (_: a: a.role) c.agents) agentCfgs));
            # Each example Agent's bundle, instantiated: a .drv path forces every skill source and extension attribute (a malformed one fails
            # the evaluation) and fetches and builds nothing. The Config Mirror alone would force only the skill names.
            agentBundles = map (c: lib.mapAttrs (_: b: b.drvPath)
              (import ./nix/bundle.nix { inherit pkgs lib; inherit (c) agents providers merger; operator = c.operator.username; inherit (c) org; webSearch = c.webSearch.apiKeyFile != null; })) agentCfgs;
            agentsGuide = builtins.readFile ./docs/agents.md;
            agentsUnquoted = lib.filter (f: !lib.hasInfix (builtins.readFile (agentsDir + "/${f}")) agentsGuide) agentFiles;
            installDir = ./nix/examples/install;
            installFlake = import (installDir + "/flake.nix");
            installHost = (installFlake.outputs {
              nixpkgs = nixpkgs;
              ferromancer = self;
              sops-nix.nixosModules.sops = sopsStub;
            }).nixosConfigurations.myhost;
            install = fails installHost.config.assertions;
            guide = builtins.readFile ./docs/install.md;
            unquoted = lib.filter (f: !lib.hasInfix (builtins.readFile (installDir + "/${f}")) guide) [ "flake.nix" "ferro.nix" ];
          in
          assert lib.assertMsg (default == "") "the default host has a failing assertion: ${default}";
          assert lib.assertMsg (install == "") "the install guide's host has a failing assertion: ${install}";
          assert lib.assertMsg (installHost.config.services.ferromancer.enable
            && installHost.config.microvm.vms ? ferro) "the install guide's host does not enable the Ferro";
          assert lib.assertMsg (unquoted == [ ]) "docs/install.md must quote these files of nix/examples/install verbatim: ${toString unquoted}";
          assert lib.assertMsg (agentFailures == [ ]) "the Agents guide's examples have failing assertions: ${lib.concatStringsSep "; " agentFailures}";
          assert lib.assertMsg (agentRoles == [ "implementer" "owner" "planner" "reviewer" ]) "the Agents guide's examples must declare an Agent of every Role (got ${toString agentRoles})";
          assert lib.assertMsg (lib.any (c: lib.any (p: p.api != null) (lib.attrValues c.providers)) agentCfgs) "the Agents guide's examples must include a provider with an endpoint of its own";
          assert lib.assertMsg (builtins.deepSeq agentBundles true) "the Agents guide's examples must instantiate their Agents' bundles";
          assert lib.assertMsg (agentsUnquoted == [ ]) "docs/agents.md must quote these files of nix/examples/agents verbatim: ${toString agentsUnquoted}";
          assert lib.assertMsg (example == "") "the dev host of the example config has a failing assertion: ${example}";
          assert mirrorChecks;
          pkgs.runCommand "assertions" { } "touch $out";
        # Bad Agent config fails the build with a message that names the problem; zero Agents is fine (`runner`).
        agent-assertions =
          let
            expect = what: extra: needle:
              assert lib.assertMsg (lib.hasInfix needle (failures extra)) "${what}: expected '${needle}' in:\n${failures extra}";
              true;
            agents = a: { services.ferromancer.agents = a; };
            merged = m: a: { services.ferromancer = { agents = a; merger = m; }; };
          in
          assert lib.assertMsg (failures { } == "") "zero agents must be valid";
          assert lib.assertMsg (failures (merged "dev" { dev = agent; reviewer = agent // { role = "reviewer"; reportsTo = "dev"; }; }) == "") "valid agents rejected";
          assert lib.assertMsg (failures (agents { dev = agent // { title = "Lead planner"; }; rev = agent // { title = null; }; }) == "") "a Title, set or null, must be valid";
          assert expect "bad username" (agents { "bad name" = agent; }) "not a valid Gitea username";
          assert expect "case clash" (agents { Dev = agent; dev = agent; }) "unique ignoring case";
          assert expect "operator clash" (agents { op = agent; }) "clashes with the Operator";
          assert expect "negative cap" (agents { dev = agent // { dailyCostCap = -1; }; }) "agents.dev.dailyCostCap: -1 is negative";
          assert lib.assertMsg (failures (agents { dev = agent // { dailyCostCap = 0; }; }) == "" && failures (agents { dev = agent // { dailyCostCap = null; }; }) == "") "a cap of 0 or null must be valid";
          assert expect "operator named like the org" { services.ferromancer.org = "OP"; } "operator.username: `op` is the org's name";
          assert expect "declared ferro skill" (agents { dev = agent // { skills = [ { builtin = "ferro"; } ]; }; }) "agents.dev.skills: `ferro` and `coding-standards` are not declared: every Agent has them";
          assert expect "declared coding-standards skill" (agents { dev = agent // { skills = [ { builtin = "coding-standards"; } ]; }; }) "agents.dev.skills: `ferro` and `coding-standards` are not declared";
          assert lib.assertMsg (failures (agents { dev = agent // { skills = [ { builtin = "code-review"; } { inline = { name = "hi"; text = "x"; }; } ]; }; }) == "") "other skills must be valid";
          assert expect "undeclared provider" (agents { dev = agent // { model = "openai/m"; }; }) "provider declared";
          assert expect "missing reportsTo" (agents { dev = agent // { reportsTo = "ghost"; }; }) "agents.dev.reportsTo: there is no Agent named `ghost`";
          # A manager chain must end: no cycle, however short (the tree of the web interface needs a root).
          assert expect "reportsTo cycle" (agents { a = agent // { reportsTo = "b"; }; b = agent // { reportsTo = "c"; }; c = agent // { reportsTo = "a"; }; d = agent // { reportsTo = "a"; }; })
            "agents.a.reportsTo: it closes a cycle: a -> b -> c -> a.";
          assert expect "two-Agent cycle, a" (agents { a = agent // { reportsTo = "b"; }; b = agent // { reportsTo = "a"; }; d = agent // { reportsTo = "a"; }; })
            "agents.a.reportsTo: it closes a cycle: a -> b -> a.";
          assert expect "two-Agent cycle, b" (agents { a = agent // { reportsTo = "b"; }; b = agent // { reportsTo = "a"; }; d = agent // { reportsTo = "a"; }; })
            "agents.b.reportsTo: it closes a cycle: b -> a -> b.";
          assert lib.assertMsg (!lib.hasInfix "agents.d." (failures (agents { a = agent // { reportsTo = "b"; }; b = agent // { reportsTo = "a"; }; d = agent // { reportsTo = "a"; }; })))
            "an Agent that only leads into a cycle is not part of it";
          assert expect "self-report" (agents { dev = agent // { reportsTo = "dev"; }; }) "agents.dev.reportsTo: it closes a cycle: dev -> dev.";
          assert lib.assertMsg (failures (agents { boss = agent // { role = "owner"; }; lead = agent // { reportsTo = "boss"; }; dev = agent // { reportsTo = "lead"; }; rev = agent // { reportsTo = "lead"; }; solo = agent; }) == "") "a valid tree rejected";
          # The Merger (merge-queue 02): required once there is a reviewer, and an Agent that can push. Agents and no reviewer, or none at all, need none.
          assert lib.assertMsg (failures { } == "" && failures (agents { dev = agent; plan = agent // { role = "planner"; }; }) == "") "a Ferro with no reviewer needs no Merger";
          assert expect "reviewer, no Merger" (agents { dev = agent; rev = agent // { role = "reviewer"; }; }) "merger: the Ferro has a reviewer (rev) but no Merger";
          assert expect "undeclared Merger" (merged "ghost" { dev = agent; }) "merger: there is no Agent named `ghost`";
          assert expect "planner Merger" (merged "plan" { plan = agent // { role = "planner"; }; }) "merger: `plan` is a planner, which cannot push";
          assert expect "reviewer Merger" (merged "rev" { rev = agent // { role = "reviewer"; }; }) "merger: `rev` is a reviewer, which cannot push";
          assert lib.assertMsg (failures (merged "boss" { boss = agent // { role = "owner"; }; rev = agent // { role = "reviewer"; }; }) == "") "an owner may be the Merger";
          # An unknown Role is rejected by the option type.
          assert !(builtins.tryEval (hostWith (agents { x = agent // { role = "boss"; }; })).config.services.ferromancer.agents.x.role).success;
          pkgs.runCommand "agent-assertions" { } "touch $out";
        # Each Agent's Pi bundle: its provider, model, thinking and exclusions, the prompt order, telemetry off, and a
        # change to one Agent's config moves only that Agent's store path.
        pi-bundle =
          let
            custom = { apiKeyFile = "/run/secrets/local"; baseUrl = "http://x/v1"; api = "openai-completions"; };
            dev = agent // { role = "implementer"; thinking = "high"; prompt = "DEV-PROMPT"; tools.exclude = [ "bash" ]; };
            rev = agent // { role = "reviewer"; model = "local/qwen/7b"; defaultExtensions.exclude = [ "mcp" "todo" ]; subagent.enable = true; };
            boss = agent // { role = "owner"; prompt = "BOSS-PROMPT"; mcpServers.files = { command = "x"; args = [ "/workspace" ]; }; };
            plan = agent // { role = "planner"; };
            # Every Role with every exclusion option used up: the `ferro` and `coding-standards` skills still come (ticket docs/04, coding-standards 02).
            lean = lib.listToAttrs (map (role: lib.nameValuePair "lean-${role}" (agent // { inherit role; tools.exclude = [ "read" "bash" "edit" "write" ]; defaultExtensions.exclude = [ "mcp" "todo" "web-search" "web-fetch" ]; })) [ "owner" "planner" "implementer" "reviewer" ]);
            bundles = { devAgent ? dev, local ? custom }:
              let c = (hostWith { services.ferromancer = { agents = { inherit rev boss plan; dev = devAgent; } // lean; providers.local = local; }; }).config.services.ferromancer;
              in import ./nix/bundle.nix { inherit pkgs lib; inherit (c) agents providers merger; operator = c.operator.username; inherit (c) org; webSearch = true; };
            b = bundles { };
            moved = other: lib.attrNames (lib.filterAttrs (n: v: v.outPath != b.${n}.outPath) other);
          in
          assert lib.assertMsg (lib.all (n: lib.elem "ferro" b.${n}.skillNames && lib.elem "coding-standards" b.${n}.skillNames) (lib.attrNames b)) "every Agent's bundle holds the ferro and coding-standards skills, whatever its Role or exclusions";
          assert lib.assertMsg (moved (bundles { devAgent = dev // { prompt = "other"; }; }) == [ "dev" ]) "a prompt change must move only dev's bundle";
          assert lib.assertMsg (moved (bundles { devAgent = dev // { tools.exclude = [ ]; }; }) == [ "dev" ]) "an exclusion change must move only dev's bundle";
          assert lib.assertMsg (moved (bundles { local = custom // { baseUrl = "http://y/v1"; }; }) == [ "rev" ]) "a provider change must move only its Agents' bundles";
          pkgs.runCommand "pi-bundle" { nativeBuildInputs = [ pkgs.jq ]; } ''
            jq -e '.defaultProvider == "anthropic" and .defaultModel == "m" and .defaultThinkingLevel == "high"
              and .defaultTools == ["-bash"] and .enableInstallTelemetry == false and .defaultProjectTrust == "never" and .retry == {provider: {maxRetries: 1}}' ${b.dev}/settings.json
            jq -e '.defaultProvider == "local" and .defaultModel == "qwen/7b" and (has("defaultThinkingLevel") | not) and (has("defaultTools") | not)
              and .enableInstallTelemetry == false' ${b.rev}/settings.json
            jq -e '.providers == {anthropic: {apiKey: "$FERRO_API_KEY"}}' ${b.dev}/models.json
            jq -e '.providers.local == {apiKey: "$FERRO_API_KEY", baseUrl: "http://x/v1", api: "openai-completions", models: [{id: "qwen/7b", reasoning: false}]}' ${b.rev}/models.json
            # The default extension set (ticket 18): every Agent has MCP (Pi's built-in, with no servers unless declared), todo, web search and web
            # fetch; one that excludes some lacks exactly those, and only one with `subagent.enable` has sub-agents.
            pkgs_of() { jq -r '.packages[]' $1/settings.json | while read -r p; do jq -r .name $p/package.json; done | sort | tr '\n' ' '; }
            test "$(pkgs_of ${b.dev})" = "@ravshansbox/pi-todo @zeldrisho/pi-web-search ferro-web-fetch "
            test "$(pkgs_of ${b.boss})" = "$(pkgs_of ${b.dev})"
            jq -e 'has("extensions") | not' ${b.dev}/settings.json
            jq -e '.mcpServers == {}' ${b.dev}/mcp.json
            jq -e '.mcpServers == {files: {command: "x", args: ["/workspace"]}}' ${b.boss}/mcp.json
            test "$(pkgs_of ${b.rev})" = "@ravshansbox/pi-subagent @zeldrisho/pi-web-search ferro-web-fetch "
            jq -e '.extensions == ["-builtin:mcp"]' ${b.rev}/settings.json
            # Every Role's prompt is the base, its Role default, then the Agent's own, in that order.
            ${lib.concatMapStrings (x: ''
              { sed 's/@operator@/op/;s/@org@/ferro/' ${./nix/prompts/base.md}; echo; cat ${./nix/prompts/${x.role}.md}; ${lib.optionalString (x.own != "") "echo; echo ${x.own};"} } | diff - ${b.${x.name}}/APPEND_SYSTEM.md
            '') [
              { name = "dev"; role = "implementer"; own = "DEV-PROMPT"; }
              { name = "rev"; role = "reviewer"; own = ""; }
              { name = "boss"; role = "owner"; own = "BOSS-PROMPT"; }
              { name = "plan"; role = "planner"; own = ""; }
            ]}
            # The Operator's configured username and the org are in every prompt, never the placeholder.
            ${lib.concatMapStrings (n: "grep -qF 'Gitea account `op`' ${b.${n}}/APPEND_SYSTEM.md\n") [ "dev" "rev" "boss" "plan" ]}
            ${lib.concatMapStrings (n: "grep -qF 'organisation `ferro`' ${b.${n}}/APPEND_SYSTEM.md\n") [ "dev" "rev" "boss" "plan" ]}
            grep -RE '@(operator|org)@' ${b.dev} ${b.rev} && exit 1
            # GLOSSARY.md's "Avoid" terms (and bare "chat" and "memory") do not appear in the prompts.
            grep -nwiE 'instance|deployment|node|bot|worker|employee|permissions?|rank|session|job|heartbeat|thread|sandbox|container|home|lock|eligible|handoff|alert|ready|unblocked|admin|user|human|config repo|settings repo|knowledge base' ${./nix/prompts}/*.md && exit 1
            grep -nwP 'chat|Chat(?! (Run|Memory))|(?<!Chat )[Mm]emory(?!`)' ${./nix/prompts}/*.md && exit 1
            # An owner's bundle has its Role's default skills (ticket 47), the planner's is to-tickets (ticket 48), the implementer's implement and tdd (ticket 49), the reviewer's review, with no lens until it declares one such as code-review (ticket 50), and a skill says nothing of GitHub, local trackers or Claude Code.
            # Every Agent also has the `ferro` skill (ticket docs/04), and its glossary is the repo's, copied whole, and the `coding-standards` skill (coding-standards 02) with all its pages.
            test "$(ls ${b.boss}/skills)" = "$(printf '%s\n' coding-standards domain-modeling ferro grill-with-docs to-spec)"
            test "$(ls ${b.plan}/skills)" = "$(printf '%s\n' coding-standards ferro to-tickets)"
            test "$(ls ${b.dev}/skills)" = "$(printf '%s\n' coding-standards ferro implement tdd)"
            test "$(ls ${b.rev}/skills)" = "$(printf '%s\n' coding-standards ferro review)"
            ${lib.concatMapStrings (n: ''
              test -r ${b.${n}}/skills/ferro/SKILL.md
              cmp ${./GLOSSARY.md} ${b.${n}}/skills/ferro/GLOSSARY.md
              # Every page of `coding-standards` is beside its SKILL.md: diff fails on a page missing from the bundle, or one that differs.
              diff -r ${./nix/skills/coding-standards} ${b.${n}}/skills/coding-standards
            '') (lib.attrNames b)}
            # The implementer's skill uses devenv by default (ticket 49) and writes its own above the clone, out of the pull request (coding-standards 04).
            grep -qF 'devenv shell --' ${./nix/skills/implement/SKILL.md}
            grep -qF 'devenv test' ${./nix/skills/implement/SKILL.md}
            grep -qF 'directory above the clone' ${./nix/skills/implement/SKILL.md}
            grep -qF 'devenv init' ${./nix/skills/implement/SKILL.md} && exit 1
            grep -qF 'rust-overlay' ${./nix/skills/implement/SKILL.md} && exit 1
            grep -qF 'nixpkgs-python' ${./nix/skills/implement/SKILL.md} && exit 1
            grep -rniP '\bgh\b|github(?!:[\w.-]+/[\w.-]+)|\.scratch|linear|sub-?agents?|skill tool|slash command|AskUserQuestion' ${./nix/skills} && exit 1
            # The reviewer's own bundle (skills and prompt, following the store links) names no GitHub tooling, and its skill reviews with gt. A flake
            # reference (`github:<owner>/<repo>`, in the coding-standards Nix page) is not tooling, so the scan allows it as the skills scan above does.
            grep -RniP '\bgh\b|github(?!:[\w.-]+/[\w.-]+)|\.scratch' ${b.rev}/skills ${b.rev}/APPEND_SYSTEM.md && exit 1
            grep -qF 'gt pr review' ${b.rev}/skills/review/SKILL.md
            # No Agent merges (ADR 0005): neither the skill nor the prompt has one run `gt pr merge`.
            grep -F 'gt pr merge' ${b.rev}/skills/review/SKILL.md ${b.rev}/APPEND_SYSTEM.md && exit 1
            # A reviewer never pushes (ticket 92): Gitea refuses it (the `review` and `boot` checks), and neither the skill nor the prompt tells it to; a Rework's push after the review is not merged unseen, since the Merge Queue merges only the head an approval was given on.
            grep -iE 'git push|fixes i pushed|push a fix|may push' ${b.rev}/skills/review/SKILL.md ${b.rev}/APPEND_SYSTEM.md && exit 1
            touch $out
          '';
        # Every `gt` command the built-in skills show exists in the pinned gt, with those flags and JSON fields (ticket 47).
        skills-gt = pkgs.runCommand "skills-gt" { nativeBuildInputs = [ (pkgs.callPackage ./nix/gitea-cli.nix { }) pkgs.python3 ]; } ''
          python3 -I ${./nix/tests/skills-gt.py} ${./nix/skills}
          touch $out
        '';
        # A pinned GitHub, built-in and inline skill and a pinned npm and git extension all load in real Pi, offline.
        pi-packages = import ./nix/pi-packages-test.nix { inherit pkgs lib hostWith agent; };
        # The default extension set in real Pi, offline, against a mock model (ticket 18): the default bundle with `subagent.enable` offers todo, subagent,
        # web_fetch and web_search with MCP present and idle, a bundle with some excluded (and sub-agents left off) lacks them, a Run without a Brave key has no web_search, and a declared
        # stdio MCP server's tool is offered. A sub-agent that delegates again reports every child's usage in its tool result (ticket 95); the check's
        # output holds that real result, the sample behind tests/fixtures/subagent-tool-execution-end.json.
        default-extensions =
          let
            bundle = webSearch: n: a:
              let c = (hostWith { services.ferromancer.agents.${n} = agent // a; }).config.services.ferromancer;
              in (import ./nix/bundle.nix { inherit pkgs lib webSearch; inherit (c) agents providers merger; operator = c.operator.username; inherit (c) org; }).${n};
            def = bundle true "def" { subagent.enable = true; };
            lean = bundle true "lean" { defaultExtensions.exclude = [ "mcp" "todo" "web-fetch" ]; };
            keyless = bundle false "keyless" { };
            mcp = bundle true "mcp" { mcpServers.echo = { command = "${pkgs.nodejs}/bin/node"; args = [ ./nix/tests/mcp-echo.js ]; exposure = "direct"; }; };
          in
          pkgs.runCommand "default-extensions" { } ''
            # A Run's writable copies of the bundles.
            cp -rL --no-preserve=mode ${def} def && cp -rL --no-preserve=mode ${lean} lean && cp -rL --no-preserve=mode ${keyless} keyless && cp -rL --no-preserve=mode ${mcp} mcp
            mkdir $out
            ${pkgs.nodejs}/bin/node ${./nix/tests/default-extensions.js} ${pkgs.pi-coding-agent}/bin/pi $PWD/def $PWD/lean $PWD/keyless $PWD/mcp $out/subagent-tool-execution-end.json
          '';
        # The ask_operator and memory extensions in real Pi, offline, against a mock model: the tool is registered with `-e` (a Chat Run) and
        # absent without it (a Task Run), Pi raises the extension UI request, and the answer, a dismissal or an abort reaches the tool.
        ask-operator = pkgs.runCommand "ask-operator" { } ''
          ${pkgs.nodejs}/bin/node ${./nix/tests/ask-operator.js} ${pkgs.pi-coding-agent}/bin/pi ${./nix/extensions/ask-operator} ${./nix/extensions/memory}
          touch $out
        '';
        # The chat page's question cards in headless Chromium, the built SPA against a mock API: the Run is found after a reload from the
        # pending question, and each kind of card is answered by clicking (a 409 and an answered-already card included).
        question-card = pkgs.runCommand "question-card" { FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; }; } ''
          ${pkgs.nodejs}/bin/node ${./nix/tests/question-card.js} ${pkgs.chromium}/bin/chromium ${pkgs.callPackage ./nix/web.nix { }}
          touch $out
        '';
        # src/pi.rs's types are written against one Pi version; fail when nixpkgs' Pi moves off it.
        pi-pin =
          let
            line = lib.findFirst (lib.hasPrefix "pub const PI_VERSION") "" (lib.splitString "\n" (builtins.readFile ./src/pi.rs));
            pinned = builtins.head (builtins.match ''.*"([^"]+)".*'' line);
          in
          assert lib.assertMsg (pinned == pkgs.pi-coding-agent.version)
            "src/pi.rs targets Pi ${pinned} but the flake has ${pkgs.pi-coding-agent.version}: re-check the RPC types, then bump PI_VERSION";
          # The guest runs that Pi, offline, keeping its own session files out of the Workspace.
          assert lib.assertMsg (host.config.microvm.vms.ferro.config.config.ferromancer.pi.command == [ "${pkgs.pi-coding-agent}/bin/pi" "--mode" "rpc" "--no-session" ])
            "the guest's default Pi command is not the pinned Pi in RPC mode with --no-session";
          pkgs.runCommand "pi-pin" { } "touch $out";
        # The qemu user-mode gateway (which it forwards to the host's loopback) is dropped for the pool users, by uid, and for the Nix build users.
        run-firewall =
          let
            guest = host.config.microvm.vms.ferro.config.config;
            rules = guest.networking.nftables.tables.ferro-runs.content;
          in
          # The build-time ruleset check is on (ticket 73 had to turn it off: names did not resolve in the build sandbox; numbers do).
          assert guest.networking.nftables.checkRuleset;
          assert lib.hasInfix "meta skuid { 40001, 40002, 40003, 40004 } ip daddr { 10.0.2.2 } drop" rules;
          # The Nix build users (a Run's fixed-output builds share the guest's network namespace) get neither its services nor the gateway.
          assert lib.hasInfix "meta skgid 30000 fib daddr type local drop" rules && lib.hasInfix "meta skgid 30000 ip daddr { 10.0.2.2 } drop" rules;
          # Ticket 136: every private, link-local and CGNAT range is dropped for both, in both families, except the qemu resolver's port 53; the
          # accepts come before the drops in the chain (the VM check proves the order). No address is allowed by default, and the host option's
          # value reaches the guest's rules.
          assert lib.all (who:
            lib.hasInfix "${who} ip daddr { 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16, 100.64.0.0/10 } drop" rules
            && lib.hasInfix "${who} ip6 daddr { fc00::/7, fe80::/10 } drop" rules
            && lib.hasInfix "${who} ip daddr { 10.0.2.3 } meta l4proto { tcp, udp } th dport 53 accept" rules
            && lib.hasInfix "${who} ip6 daddr { fec0::3 } meta l4proto { tcp, udp } th dport 53 accept" rules)
            [ "meta skuid { 40001, 40002, 40003, 40004 }" "meta skgid 30000" ];
          assert host.config.services.ferromancer.runAllowedAddresses == [ ] && !lib.hasInfix "} accept" (lib.replaceStrings [ "th dport 53 accept" ] [ "" ] rules);
          assert
            let r = (hostWith { services.ferromancer.runAllowedAddresses = [ "192.168.1.20" "10.1.0.0/16" "fd00::5" ]; }).config.microvm.vms.ferro.config.config.networking.nftables.tables.ferro-runs.content;
            in lib.hasInfix "meta skgid 30000 ip daddr { 192.168.1.20, 10.1.0.0/16 } accept" r && lib.hasInfix "meta skgid 30000 ip6 daddr { fd00::5 } accept" r;
          pkgs.runCommand "run-firewall" { } "touch $out";
        # Ticket 138: the host's own table that drops qemu's new connections to the host's own addresses (not the guest's: nix/host.nix). Its text is
        # built (and so `nft --check`ed, with the user as a number) in the check's own derivation, not read at evaluation.
        host-firewall-rules =
          let
            svc = host.config.systemd.services;
            unit = svc.ferromancer-host-firewall;
            file = lib.last (lib.splitString " " unit.serviceConfig.ExecStart);
          in
          # qemu's uid is the one `microvm@` runs as (microvm.nix's `user`), the one the rules name.
          assert svc."microvm@".serviceConfig.User == "microvm";
          # The Ferro starts after the rules and not without them; a flush by the nftables firewall (reload, restart) loads them again.
          assert svc."microvm@ferro".requires == [ "ferromancer-host-firewall.service" ] && svc."microvm@ferro".after == [ "ferromancer-host-firewall.service" ];
          assert unit.serviceConfig.ExecReload == unit.serviceConfig.ExecStart;
          assert unit.after == [ "nftables.service" ] && unit.partOf == [ "nftables.service" ] && unit.unitConfig.ReloadPropagatedFrom == [ "nftables.service" ];
          # It enables no firewall of the host's: no `networking.nftables` option is set by the module.
          assert !host.config.networking.nftables.enable;
          pkgs.runCommand "host-firewall-rules" { inherit file; } ''
            for r in \
              'add table inet ferromancer-host' \
              'delete table inet ferromancer-host' \
              'type filter hook output priority filter; policy accept;' \
              'meta skuid "microvm" fib daddr type local tcp dport 53 accept' \
              'meta skuid "microvm" fib daddr type local udp dport 53 accept' \
              'meta skuid "microvm" fib daddr type local ct state new drop'; do
              grep -qxF "$r" <(sed 's/^ *//' $file) || { echo "missing: $r" >&2; cat $file >&2; exit 1; }
            done
            # Only the one drop, only for new connections, and the accepts come first.
            [ "$(grep -c drop $file | tr -d ' ')" = 1 ] && [ "$(grep -n 'dport 53 accept' $file | head -1 | cut -d: -f1)" -lt "$(grep -n drop $file | cut -d: -f1)" ]
            touch $out
          '';
        host-firewall = import ./nix/host-firewall-test.nix { inherit self pkgs; };
        # Secrets reach the guest through a read-only share of a root-only copy of the declared files
        # and systemd credentials, never the store, and never the rest of the host's secrets directory.
        secrets-share =
          let
            guest = host.config.microvm.vms.ferro.config.config;
            creds = u: guest.systemd.services.${u}.serviceConfig.LoadCredential;
            # copy script, source dir, staging dir, then the declared files relative to the source
            exec = lib.splitString " " host.config.systemd.services.ferromancer-secrets.serviceConfig.ExecStart;
            staged = builtins.elemAt exec 2;
          in
          assert builtins.any (sh: sh.tag == "secrets" && sh.proto == "virtiofs" && sh.readOnly
            && sh.source == staged && sh.mountPoint == "/run/host-secrets") guest.microvm.shares;
          assert staged != "/run/secrets" && builtins.elemAt exec 1 == "/run/secrets";
          assert lib.drop 3 exec == [ "op" "anthropic" ];
          # Provider keys go to a Run's unit alone (ferro-run), and the Operator's password to bootstrap alone: the backend holds its own token (ticket 65).
          assert !(guest.systemd.services.ferromancer.serviceConfig ? LoadCredential);
          assert creds "ferromancer-bootstrap" == "operator-password:/run/host-secrets/op";
          # Run the real copy command on a secrets directory holding an undeclared file: it must not appear.
          pkgs.runCommand "secrets-share" { } ''
            mkdir src; echo k > src/op; echo k > src/anthropic; echo other > src/undeclared
            echo stale > src/old; mkdir -p dst; echo stale > dst/old
            ${builtins.elemAt exec 0} $PWD/src $PWD/dst ${toString (lib.drop 3 exec)} missing  # a missing declared file is skipped
            [ "$(ls dst | sort | tr '\n' ' ')" = "anthropic op " ] || { ls -la dst; exit 1; }
            touch $out
          '';
      };
    };
}
