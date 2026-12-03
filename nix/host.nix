{ self, microvm }:
{ config, lib, pkgs, ... }:
let
  cfg = config.services.ferromancer;
  guestSecrets = "/run/host-secrets";
  inSecrets = p: lib.hasPrefix "${cfg.secretsDir}/" p;
  toGuest = p: guestSecrets + lib.removePrefix cfg.secretsDir p;
  # Only this root-only copy of the declared files is shared, never `secretsDir` itself.
  staged = "/run/ferromancer-secrets";
  declared = [ cfg.operator.passwordFile ] ++ lib.mapAttrsToList (_: p: p.apiKeyFile) cfg.providers
    ++ lib.optional (cfg.webSearch.apiKeyFile != null) cfg.webSearch.apiKeyFile;
  # This module's own assertions, as `config.assertions` takes them, and assigned to the internal
  # `services.ferromancer.assertions` too: the flake's checks read them there, so each case does not force every
  # other NixOS module's assertions (ticket 119).
  ferroAssertions =
    let
      names = lib.attrNames cfg.agents;
      lower = map lib.toLower;
      # Gitea's rule, roughly: alphanumeric start, then letters, digits, `_`, `.` or `-`; no trailing dot.
      validName = n: builtins.match "[a-zA-Z0-9][a-zA-Z0-9_.-]{0,39}" n != null && !(lib.hasSuffix "." n);
      mine = "services.ferromancer.agents";
      reviewers = lib.filter (n: cfg.agents.${n}.role == "reviewer") names;
      # The Agents from `n` up its chain of managers, each once, stopping at one with no manager (`reportsTo` is checked to resolve below).
      chain = n: map (x: x.key) (builtins.genericClosure {
        startSet = [ { key = n; } ];
        operator = x: let m = cfg.agents.${x.key}.reportsTo; in lib.optional (m != null && cfg.agents ? ${m}) { key = m; };
      });
    in
    map (p: {
      assertion = inSecrets p;
      message = "services.ferromancer: secret file ${p} must be inside services.ferromancer.secretsDir (${cfg.secretsDir}).";
    }) declared
    ++ [{
      # microvm.nix only warns about this (lib/runners/qemu.nix, `mem == 2048 && machine == "microvm"`): refuse it instead.
      assertion = cfg.vm.memory != 2048;
      message = "services.ferromancer.vm.memory: qemu hangs when the microVM has exactly 2048 MiB of RAM (microvm.nix#171); use 2047, 2049 or any other size.";
    } {
      # Gitea usernames ignore case, so `Dev` and `dev` would be one account.
      assertion = lib.length (lib.unique (lower names)) == lib.length names;
      message = "${mine}: names must be unique ignoring case (Gitea usernames are case-insensitive): ${toString names}.";
    } {
      # Users and organisations share one namespace in Gitea (the Agents' check above says the same).
      assertion = lib.toLower cfg.operator.username != lib.toLower cfg.org;
      message = "services.ferromancer.operator.username: `${cfg.operator.username}` is the org's name (services.ferromancer.org); Gitea users and organisations share one namespace, so one must change.";
    }]
    ++ lib.concatMap (n: let a = cfg.agents.${n}; provider = lib.head (lib.splitString "/" a.model); in [
      {
        assertion = validName n;
        message = "${mine}.${n}: `${n}` is not a valid Gitea username (1-40 characters: letters, digits, `_`, `.`, `-`; starts with a letter or digit; no trailing dot).";
      }
      {
        # Users and orgs share one namespace in Gitea.
        assertion = !(builtins.elem (lib.toLower n) (lower [ cfg.operator.username cfg.org ]));
        message = "${mine}.${n}: the name clashes with the Operator's username or the org (${cfg.operator.username}, ${cfg.org}).";
      }
      {
        assertion = lib.hasInfix "/" a.model && cfg.providers ? ${provider};
        message = "${mine}.${n}.model: `${a.model}` must be `<provider>/<model id>` with a provider declared in services.ferromancer.providers (declared: ${toString (lib.attrNames cfg.providers)}).";
      }
      {
        assertion = a.dailyCostCap == null || a.dailyCostCap >= 0;
        message = "${mine}.${n}.dailyCostCap: ${toString a.dailyCostCap} is negative; use 0 or more USD, or null for no cap.";
      }
      {
        assertion = a.reportsTo == null || cfg.agents ? ${a.reportsTo};
        message = "${mine}.${n}.reportsTo: there is no Agent named `${toString a.reportsTo}`.";
      }
      {
        # `n` is in a cycle when its manager's chain leads back to it; then its own chain is exactly the cycle.
        assertion = !(a.reportsTo != null && cfg.agents ? ${a.reportsTo} && lib.elem n (chain a.reportsTo));
        message = "${mine}.${n}.reportsTo: it closes a cycle: ${lib.concatStringsSep " -> " (chain n ++ [ n ])}. The Agents' managers must lead up to one with no `reportsTo`.";
      }
      {
        # `ferro` and `coding-standards` are in every bundle already: a declared copy would be a second one.
        assertion = !(lib.any (s: s ? builtin && lib.elem s.builtin [ "ferro" "coding-standards" ]) a.skills);
        message = "${mine}.${n}.skills: `ferro` and `coding-standards` are not declared: every Agent has them, and no option adds or removes them. Remove the entry.";
      }
    ]) names
    ++ [{
      # Only reviewer approvals fill a Merge Queue, and each queue's conflicts are settled by the Merger (ADR 0005). No reviewer, no queue: Agents can still be added one at a time.
      assertion = reviewers == [ ] || cfg.merger != null;
      message = "services.ferromancer.merger: the Ferro has a reviewer (${toString reviewers}) but no Merger; name the Agent that resolves conflicts at the front of a Merge Queue, an owner or an implementer.";
    } {
      assertion = cfg.merger == null || cfg.agents ? ${cfg.merger};
      message = "services.ferromancer.merger: there is no Agent named `${toString cfg.merger}`.";
    } {
      # A Resolution pushes to the pull request's branch with the Merger's Role, and neither a planner nor a reviewer can push.
      assertion = cfg.merger == null || !(cfg.agents ? ${cfg.merger}) || builtins.elem cfg.agents.${cfg.merger}.role [ "owner" "implementer" ];
      message = "services.ferromancer.merger: `${toString cfg.merger}` is ${if cfg.merger != null && cfg.agents ? ${cfg.merger} then "a ${cfg.agents.${cfg.merger}.role}" else "not an Agent"}, which cannot push; the Merger must be an owner or an implementer.";
    }];
  # Ticket 138. qemu's user-mode NIC opens a Run's connection from the host itself, so the host's own addresses (loopback included, which the
  # host's firewall trusts, and the global ones it would keep from the internet) answer a Run. This drops qemu's new connections to any local
  # address, in both families, except port 53: slirp forwards the guest's DNS to the nameservers in the host's /etc/resolv.conf, often a local stub.
  # Only new connections: replies on the forwarded port's inbound ones (`http://localhost`, or from the LAN) are established.
  # qemu's uid is whoever `microvm@` runs as: read from the unit, not assumed (microvm.nix's `user`).
  qemuUser = config.systemd.services."microvm@".serviceConfig.User;
  hostTable = "ferromancer-host";
  hostFirewallRules = pkgs.writeTextFile {
    name = "ferromancer-host-firewall.nft";
    # The table has its own, so no firewall of the host is touched or switched to nftables: it coexists with the iptables firewall's
    # (separate tables, each base chain runs and a drop in any wins) and with the nftables one's. The `add` then `delete` makes the one
    # transaction work whether or not the table exists, so start and reload are the same command.
    text = ''
      add table inet ${hostTable}
      delete table inet ${hostTable}
      table inet ${hostTable} {
        chain output {
          type filter hook output priority filter; policy accept;
          meta skuid "${qemuUser}" fib daddr type local tcp dport 53 accept
          meta skuid "${qemuUser}" fib daddr type local udp dport 53 accept
          meta skuid "${qemuUser}" fib daddr type local ct state new drop
        }
      }
    '';
    # As the nixpkgs nftables module checks its ruleset; the user's name does not resolve in the build sandbox, a number does.
    checkPhase = ''
      sed 's/skuid "${qemuUser}"/skuid 0/' "$target" > ruleset.conf
      LD_PRELOAD=${pkgs.buildPackages.lklWithFirewall.lib}/lib/liblkl-hijack.so ${pkgs.buildPackages.nftables}/bin/nft --check --file ruleset.conf
    '';
  };
  nft = lib.getExe pkgs.nftables;
  copySecrets = pkgs.writeShellApplication {
    name = "ferromancer-copy-secrets";
    runtimeInputs = [ pkgs.coreutils pkgs.findutils ];
    # usage: src dst relative-file...
    text = ''
      src=$1 dst=$2
      shift 2
      install -d -m 0700 "$dst"
      find "$dst" -mindepth 1 -delete
      cd "$src"
      # A missing file is not copied (its Agents turn unhealthy, ticket 16) rather than stopping the Ferro from starting.
      for f; do
        if [ -e "$f" ]; then install -D -m 0400 "$f" "$dst/$f"; else echo "ferromancer-copy-secrets: $f is missing" >&2; fi
      done
    '';
  };
in
{
  imports = [ microvm.nixosModules.host ];

  options.services.ferromancer = {
    enable = lib.mkEnableOption "a Ferromancer microVM (Gitea + Postgres)" // { description = "Whether to run the Ferro: a microVM holding Gitea, Postgres, the Ferromancer backend and web interface, and the Agents declared in `agents`. Off by default."; };
    address = lib.mkOption {
      type = lib.types.str;
      # No default: a `localhost` one would pin clone URLs only the host itself can use into Gitea.
      description = "Host name or IP the Ferro is reached at, as the Operator and the Agents use it. It is pinned into Gitea's root URL (`http://<address>[:<port>]/gitea/`), so it appears in every clone URL. No default: a guess such as `localhost` would put clone URLs into Gitea that only the host itself can use.";
    };
    org = lib.mkOption {
      type = lib.types.str;
      default = "ferro";
      description = "Gitea organisation that holds the Ferro's repositories. Gitea users and organisations share one namespace, so no Agent may have this name or the Operator's username. The default `ferro` suits any Ferro: each runs in its own Gitea.";
    };
    secretsDir = lib.mkOption {
      type = lib.types.str; # a string, never a path: it must not be copied into the Nix store
      default = "/run/secrets";
      description = ''
        Host directory holding every secret file the other options name (`operator.passwordFile`, each provider's `apiKeyFile`,
        `webSearch.apiKeyFile`); the evaluation fails for a path outside it. Only those files are copied, root-only, to ${staged} on each
        Ferro start and shared read-only into the VM, so a rotated secret reaches the Ferro on its next start and the rest of this directory never
        reaches the guest. A declared file that is missing is skipped with a line in `journalctl -u ferromancer-secrets`. A missing provider key leaves the Agents on that
        provider unhealthy; a missing or empty `webSearch.apiKeyFile` leaves `web_search` failing for want of a key; a missing `operator.passwordFile`
        fails the guest's `ferromancer-bootstrap` unit (systemd cannot load the credential), so no Operator account is created. It is a string,
        never a path, so that it is not copied into the Nix store. The default is sops-nix's.
      '';
    };
    providers = lib.mkOption {
      default = { };
      description = "Model providers by name; the name is the `<provider>` in an Agent's `model`. None by default: declare each provider the Agents use.";
      type = lib.types.attrsOf (lib.types.submodule {
        options.apiKeyFile = lib.mkOption {
          type = lib.types.str;
          description = "Host path of a file holding the provider's API key. It must be inside `secretsDir`. Every Run of an Agent on this provider is handed the key, so code and tools the Run executes can read it.";
        };
        options.baseUrl = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          description = "URL of a custom endpoint. Alone, it routes a built-in provider through a proxy; with `api`, it declares a provider of its own. Null, the default, uses the provider's standard endpoint. Pi makes the calls from inside each Run, so an endpoint on a private address (a model server on your LAN) is out of reach until `runAllowedAddresses` names it.";
        };
        options.api = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          example = "openai-completions";
          description = "Pi API type that `baseUrl` speaks (`openai-completions`, `openai-responses`, `anthropic-messages` or `google-generative-ai`). Setting it, with `baseUrl`, declares a provider of your own; null, the default, means a built-in provider.";
        };
      });
    };
    webSearch.apiKeyFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str; # a string, never a path: it must not be copied into the Nix store
      default = null;
      description = ''
        Host path of a file holding a Brave Search API key. It must be inside `secretsDir`. Every Run is handed it like a provider key (as
        `BRAVE_SEARCH_API_KEY`), which switches on the `web_search` tool of the default `web-search` extension. Without it (null, the default)
        no Agent has `web_search`; a configured file that is missing or empty leaves the tool failing for want of a key. Like the provider key,
        code and tools a Run executes can read it.
      '';
    };
    agents = lib.mkOption {
      default = { };
      description = "The Agents, by name. Each name becomes a restricted Gitea Bot account, so it must be a valid Gitea username (letters, digits, `_`, `.` and `-`, up to 40 characters), unique ignoring case, and different from the Operator's username and from `org`. Zero Agents, the default, is valid: the Ferro then runs Gitea alone.";
      type = lib.types.attrsOf (import ./agent.nix { inherit lib; });
    };
    merger = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "builder";
      description = "The name of the Agent that resolves conflicts at the front of every Merge Queue: its Resolution merges the base into the pull request and the result merges without review (ADR 0005). Required once the Ferro declares a reviewer, because only reviewer approvals fill a queue; a Ferro with no reviewer, or no Agents, may leave it null, the default, so Agents can be added one at a time. Being the Merger is not a Role and grants nothing in Gitea: a Resolution pushes to the pull request's branch with the rights of the Merger's Role, so it must be an owner or an implementer. The evaluation fails when it names an Agent that is not declared, a planner or a reviewer.";
    };
    operator = {
      username = lib.mkOption { type = lib.types.str; description = "Operator's Gitea administrator username. No default: the Operator chooses their own account. It must differ from `org` (ignoring case) and from every Agent's name; the evaluation fails otherwise."; };
      email = lib.mkOption { type = lib.types.str; description = "Operator's email address, set on their Gitea account. No default: it is the Operator's own."; };
      passwordFile = lib.mkOption {
        type = lib.types.str; # a string, never a path: it must not be copied into the Nix store
        description = "Host path of a file holding the Operator's Gitea password. It must be inside `secretsDir`. The Operator signs in to Gitea with it. No default: a default would be a password known to everyone.";
      };
    };
    vm.maxConcurrentRuns = lib.mkOption {
      type = lib.types.ints.positive;
      default = 4;
      description = "Global cap on concurrent Runs, across all Agents; also the number of Workspaces. A Task Run over the cap waits for a Workspace to free; a chat message that finds none free is refused (HTTP 503). Every Run shares the VM's CPUs, RAM and Workspaces volume, so a higher cap needs more `vm.vcpu`, `vm.memory` and `vm.workspacesSize`. The default of 4 is a modest start for the default VM size.";
    };
    vm.vcpu = lib.mkOption {
      type = lib.types.ints.positive;
      default = 4;
      description = "Number of virtual CPUs of the Ferro's microVM, shared by Gitea, Postgres and every running Run. More concurrent Runs than vCPUs compete for CPU time, so raise it when you raise `vm.maxConcurrentRuns`. The default is 4.";
    };
    vm.memory = lib.mkOption {
      type = lib.types.ints.positive;
      default = 8192;
      description = "RAM of the Ferro's microVM, in MiB. No Run has a memory limit of its own: all Runs together share 85% of it, and the rest is kept for Gitea, Postgres and the backend (over the 85%, a Run's largest process is killed, never Gitea's), so raise it when you raise `vm.maxConcurrentRuns`. Workspaces live on disk, not in RAM. The default is 8192 (8 GiB). Exactly 2048 is refused, because qemu hangs at exactly 2 GiB (microvm.nix issue 171); use 2047, 2049 or any other size.";
    };
    vm.stateSize = lib.mkOption {
      type = lib.types.ints.positive;
      default = 10;
      description = "Size in GiB of the state volume, which holds Gitea (repositories), Postgres and the Run transcripts. The volume is sparse: it takes host disk only as it fills. It holds no Workspace, so Runs cannot fill it; raise it for many or large repositories or long-kept transcripts. The default is 10. Applies only when the image is created: changing it later does not resize an existing image.";
    };
    vm.workspacesSize = lib.mkOption {
      type = lib.types.ints.positive;
      default = 40;
      description = "Size in GiB of the Workspaces volume, shared by every running Run's Workspace (clones, build output, container images). The volume is sparse: it takes host disk only as it fills. When it is full only Runs fail, never Gitea or Postgres. There is no limit per Run: the default of 40 is 10 GiB each if the default four Runs share it evenly, but one Run can take it all and the others then fail. Applies only when the image is created: changing it later does not resize an existing image.";
    };
    vm.nixStoreSize = lib.mkOption {
      type = lib.types.ints.positive;
      default = 20;
      description = "Size in GiB of the Nix store volume: the writable layer over the guest's read-only store, which Runs fill with what they build and download (shared by all of them) and garbage collection trims, weekly and whenever a build finds under a tenth of it free (down to three quarters full). The volume is sparse: it takes host disk only as it fills. It is a volume of its own, so that a Run that fills it never reaches Postgres or Gitea. Raise it if Runs build or download a lot. The default is 20. Applies only when the image is created: changing it later does not resize an existing image.";
    };
    vm.chatIdleSeconds = lib.mkOption {
      type = lib.types.ints.positive;
      default = 15 * 60;
      description = "Seconds a Chat Run waits for the next message before it ends and its Workspace is wiped; the next message resumes the Conversation in a new Run. Global, for every chatable Agent. A Chat Run also ends early, once idle, when Runnable work is waiting for a Workspace. The default of 900 (15 minutes) frees the Workspace soon after a conversation pauses.";
    };
    runRetentionDays = lib.mkOption {
      type = lib.types.ints.positive;
      default = 30;
      description = "Days a finished Run's session file (its transcript) is kept, counted from the end of the Run. After that it is deleted and the Task Run's pane says the transcript has expired; the Run's record (metadata, tokens, cost) is kept forever. Conversations' session files are not covered: they are what a chat resumes from. The default of 30 keeps a month of transcripts for review while they take space on the state volume.";
    };
    port = lib.mkOption {
      type = lib.types.port;
      default = 80;
      description = "Host TCP port forwarded to the Ferro's HTTP port, on all host addresses. It becomes part of Gitea's root URL unless it is 80, and a port under 1024 is bound with `CAP_NET_BIND_SERVICE`. The default of 80 gives a URL with no port.";
    };
    runAllowedAddresses = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "192.168.1.20" "10.1.0.0/16" ];
      description = ''
        Addresses or CIDR ranges that Runs may reach, though they are in a private, link-local or CGNAT range. By default Runs reach the internet
        and nothing on the Operator's own networks: the VM's user-mode NIC opens a Run's connection from the host itself, so without this drop a
        Run could reach the host on its LAN address and every machine on its private networks (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`,
        `169.254.0.0/16`, `100.64.0.0/10`, `fc00::/7`, `fe80::/10`). Name here, for example, a LAN proxy, package mirror or model server, such as a
        provider's `baseUrl` that points at a machine on your network. Every Run of every Agent, and every build a Run starts, can then connect to
        everything at that address on every port, so list only machines you would let any code a Run executes talk to: opening an address exposes
        every service on it, and a range exposes every machine in it. It cannot open the VM's gateway (`10.0.2.2`, which reaches the host's
        loopback), the VM's own addresses or any address of the host itself, loopback and its public addresses included: the host drops what the
        VM's qemu connects to there (apart from DNS, port 53), whatever this option says, so a service Runs need must run on another machine. The Nix daemon's substituters and the backend are not affected: they do not run as
        a Run.
      '';
    };
    assertions = lib.mkOption {
      type = lib.types.listOf lib.types.unspecified;
      default = [ ];
      internal = true;
      visible = false;
      description = ''
        This module's own entries of `config.assertions`, unmerged with any other NixOS module's.
        It exists for the flake's checks, which would otherwise force the whole system's
        assertion list to eval each case; a host still enforces every assertion through `config.assertions`.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    microvm.vms.ferro.config = { config, pkgs, ... }: {
      imports = [ self.nixosModules.guest ];
      ferromancer.package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      ferromancer = {
        inherit (cfg) org agents merger;
        inherit (cfg.vm) maxConcurrentRuns chatIdleSeconds stateSize workspacesSize nixStoreSize;
        inherit (cfg) runRetentionDays;
        operator = cfg.operator // { passwordFile = toGuest cfg.operator.passwordFile; };
        providers = lib.mapAttrs (_: p: p // { apiKeyFile = toGuest p.apiKeyFile; }) cfg.providers;
        webSearchKeyFile = lib.mapNullable toGuest cfg.webSearch.apiKeyFile;
      };
      # qemu user-mode gateway (IPv4 and IPv6), which it forwards to the host's loopback.
      ferromancer.runBlockedAddresses = [ "10.0.2.2" "fec0::2" ];
      # qemu's own resolver (the guest's DNS from DHCP), which Runs need and which the private-range drop would otherwise cut.
      ferromancer.runDnsAddresses = [ "10.0.2.3" "fec0::3" ];
      ferromancer.runAllowedAddresses = cfg.runAllowedAddresses;
      ferromancer.rootUrl = "http://${cfg.address}${lib.optionalString (cfg.port != 80) ":${toString cfg.port}"}/gitea/";
      microvm = {
        hypervisor = "qemu";
        inherit (cfg.vm) vcpu;
        mem = cfg.vm.memory;
        # User-mode networking: the host's network config is untouched.
        interfaces = [{ type = "user"; id = "ferro"; mac = "02:00:00:00:00:01"; }];
        forwardPorts = [{ host.port = cfg.port; guest.port = 80; }];
        # Only these volumes survive a VM restart; the rest of the guest is tmpfs.
        # The guest's /nix/store is read-only (its own closure, in the store disk, never the host's store) under a writable overlay
        # on a volume of its own (ticket 21): what Runs build and download. The Nix database is kept beside it, by the guest (guest.nix).
        writableStoreOverlay = "/nix/.rw-store";
        shares = [{
          proto = "virtiofs";
          tag = "secrets";
          source = staged;
          mountPoint = guestSecrets;
          readOnly = true;
        }];
        volumes = [{
          image = "state.img";
          mountPoint = "/state";
          size = cfg.vm.stateSize * 1024; # MiB, sparse
        } {
          image = "workspaces.img"; # its own disk: a Run that fills it never reaches Postgres or Gitea
          mountPoint = "/state/workspaces";
          size = cfg.vm.workspacesSize * 1024;
        } {
          # Named after the nixpkgs it was filled under: paths in it can depend on ones in the guest's own closure, which a
          # nixpkgs update removes, so an update starts a fresh cache (the old image is the Operator's to delete).
          image = "nix-store-${lib.substring 11 8 (builtins.unsafeDiscardStringContext "${pkgs.path}")}.img";
          mountPoint = "/nix/.rw-store";
          size = cfg.vm.nixStoreSize * 1024;
        }];
        # The guest's own `ferromancer-nix-db` (guest.nix) puts the Nix database on this volume and loads the closure again, so what the overlay
        # holds is known after a restart.
      };
    };

    services.ferromancer.assertions = ferroAssertions;
    assertions = ferroAssertions;

    # Copied afresh whenever virtiofsd starts, so a rotated secret reaches the guest on the next Ferro start.
    systemd.services.ferromancer-secrets = {
      description = "Copy the Ferro's declared secrets into its share";
      serviceConfig = {
        Type = "oneshot"; # no RemainAfterExit: every start of the share reruns it
        ExecStart = lib.escapeShellArgs ([ (lib.getExe copySecrets) cfg.secretsDir staged ]
          ++ map (lib.removePrefix "${cfg.secretsDir}/") declared);
      };
    };
    systemd.services."microvm-virtiofsd@ferro" = {
      requires = [ "ferromancer-secrets.service" ];
      after = [ "ferromancer-secrets.service" ];
      overrideStrategy = "asDropin";
    };

    # The rule above, loaded before qemu starts and kept for as long as it runs (ticket 138). The Ferro does not start without it, and stops if
    # it is stopped. A host whose nftables firewall flushes the whole ruleset (`networking.nftables.flushRuleset`, on a reload or a restart)
    # takes the table with it, so a reload or restart of nftables.service reloads or restarts this one, which comes after it.
    systemd.services.ferromancer-host-firewall = {
      description = "Keep the Ferro's qemu from the host's own addresses";
      wantedBy = [ "multi-user.target" ];
      after = [ "nftables.service" ];
      partOf = [ "nftables.service" ];
      unitConfig.ReloadPropagatedFrom = [ "nftables.service" ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = "${nft} -f ${hostFirewallRules}";
        ExecReload = "${nft} -f ${hostFirewallRules}";
        ExecStop = "-${nft} delete table inet ${hostTable}";
      };
    };
    systemd.services."microvm@ferro" = {
      requires = [ "ferromancer-host-firewall.service" ];
      after = [ "ferromancer-host-firewall.service" ];
    };

    # qemu runs as the unprivileged microvm user.
    systemd.services."microvm@ferro".serviceConfig.AmbientCapabilities =
      lib.mkIf (cfg.port < 1024) [ "CAP_NET_BIND_SERVICE" ];
  };
}
