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
        assertion = a.reportsTo == null || cfg.agents ? ${a.reportsTo};
        message = "${mine}.${n}.reportsTo: there is no Agent named `${toString a.reportsTo}`.";
      }
    ]) names;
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
    enable = lib.mkEnableOption "a Ferromancer microVM (Gitea + Postgres)";
    address = lib.mkOption {
      type = lib.types.str;
      # No default: a `localhost` one would pin clone URLs only the host itself can use into Gitea.
      description = "Host name or IP the Ferro is reached at, required: it is pinned into Gitea's ROOT_URL, so it appears in the clone URLs Agents and the Operator use.";
    };
    org = lib.mkOption {
      type = lib.types.str;
      default = "ferro";
      description = "Gitea organisation that holds the Ferro's repositories.";
    };
    secretsDir = lib.mkOption {
      type = lib.types.str; # a string, never a path: it must not be copied into the Nix store
      default = "/run/secrets";
      description = ''
        Host directory (sops-nix's default) holding the secret files declared below, which must all
        live in it. Only those files are copied, root-only, to ${staged} on each Ferro start and shared
        read-only into the VM; the rest of this directory never reaches the guest.
      '';
    };
    providers = lib.mkOption {
      default = { };
      description = "Model providers.";
      type = lib.types.attrsOf (lib.types.submodule {
        options.apiKeyFile = lib.mkOption {
          type = lib.types.str;
          description = "Host path of a file holding the provider's API key, inside `secretsDir`.";
        };
        options.baseUrl = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          description = "Custom endpoint. Alone, it routes a built-in provider through a proxy; with `api`, it declares a provider of its own.";
        };
        options.api = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          example = "openai-completions";
          description = "Pi API type of a custom endpoint (openai-completions, openai-responses, anthropic-messages, google-generative-ai).";
        };
      });
    };
    webSearch.apiKeyFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str; # a string, never a path: it must not be copied into the Nix store
      default = null;
      description = ''
        Host path of a file holding a Brave Search API key, inside `secretsDir`. Every Run is handed it like a provider key (as
        `BRAVE_SEARCH_API_KEY`), which switches on the `web_search` tool of the default `web-search` extension (ticket 18). Without it
        (null) no Agent's bundle has `web_search`; a configured file that is missing or empty leaves the tool failing for want of a key. Like the provider key, code and tools a Run executes can read it.
      '';
    };
    agents = lib.mkOption {
      default = { };
      description = "The Agents. Each becomes a restricted Gitea Bot account. Zero is valid.";
      type = lib.types.attrsOf (import ./agent.nix { inherit lib; });
    };
    operator = {
      username = lib.mkOption { type = lib.types.str; description = "Operator's Gitea admin username."; };
      email = lib.mkOption { type = lib.types.str; description = "Operator's email address."; };
      passwordFile = lib.mkOption {
        type = lib.types.str; # a string, never a path: it must not be copied into the Nix store
        description = "Host path of a file holding the Operator's Gitea password, inside `secretsDir`.";
      };
    };
    vm.maxConcurrentRuns = lib.mkOption {
      type = lib.types.ints.positive;
      default = 4;
      description = "Global cap on concurrent Runs; also the size of the Workspace pool.";
    };
    vm.vcpu = lib.mkOption {
      type = lib.types.ints.positive;
      default = 4;
      description = "Virtual CPUs of the Ferro's microVM.";
    };
    vm.memory = lib.mkOption {
      type = lib.types.ints.positive;
      default = 8192;
      description = "RAM of the Ferro's microVM in MiB. Never 2048: qemu hangs at exactly 2 GiB (microvm.nix#171, asserted below).";
    };
    vm.stateSize = lib.mkOption {
      type = lib.types.ints.positive;
      default = 10;
      description = "Size in GiB of the state volume (sparse: it takes disk only as it fills). It holds Gitea, Postgres and the Run transcripts, and never a Workspace, so Runs cannot fill it.";
    };
    vm.workspacesSize = lib.mkOption {
      type = lib.types.ints.positive;
      default = 40;
      description = "Size in GiB of the Workspaces volume (sparse: it takes disk only as it fills), shared by every running Run's Workspace (clones, build output, container images). When it is full only Runs fail, never Gitea or Postgres. Both volume sizes apply only when the image is created.";
    };
    vm.nixStoreSize = lib.mkOption {
      type = lib.types.ints.positive;
      default = 20;
      description = "Size in GiB of the Nix store volume (sparse: it takes disk only as it fills): the writable layer over the guest's read-only store, which Runs fill with what they build and download (shared by all of them) and the weekly GC trims. Of its own, so that a Run that fills it never reaches Postgres or Gitea. Applies only when the image is created.";
    };
    vm.chatIdleSeconds = lib.mkOption {
      type = lib.types.ints.positive;
      default = 15 * 60;
      description = "How long a Chat Run waits for the next message before it ends and its Workspace is wiped; the next message resumes the Conversation in a new Run. Global, for every chatable Agent. A Chat Run also ends early, once idle, when Runnable work is waiting for a Workspace.";
    };
    runRetentionDays = lib.mkOption {
      type = lib.types.ints.positive;
      default = 30;
      description = "Days a finished Run's session file (its transcript) is kept, counted from the end of the Run. After that it is deleted and the Run page says the transcript has expired; the Run row (metadata, tokens, cost) is kept forever. Conversations' session files are not covered: they are what a chat resumes from.";
    };
    port = lib.mkOption {
      type = lib.types.port;
      default = 80;
      description = "Host port forwarded to the Ferro's HTTP port, on all host addresses.";
    };
    assertions = lib.mkOption {
      type = lib.types.listOf lib.types.unspecified;
      default = [ ];
      internal = true;
      visible = false;
      description = ''
        This module's own entries of `config.assertions`, unmerged with any other NixOS module's.
        It exists for the flake's checks (ticket 119), which would otherwise force the whole system's
        assertion list to eval each case; a host still enforces every assertion through `config.assertions`.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    microvm.vms.ferro.config = { config, pkgs, ... }: {
      imports = [ self.nixosModules.guest ];
      ferromancer.package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      ferromancer = {
        inherit (cfg) org agents;
        inherit (cfg.vm) maxConcurrentRuns chatIdleSeconds;
        inherit (cfg) runRetentionDays;
        operator = cfg.operator // { passwordFile = toGuest cfg.operator.passwordFile; };
        providers = lib.mapAttrs (_: p: p // { apiKeyFile = toGuest p.apiKeyFile; }) cfg.providers;
        webSearchKeyFile = lib.mapNullable toGuest cfg.webSearch.apiKeyFile;
      };
      # qemu user-mode gateway (IPv4 and IPv6), which it forwards to the host's loopback.
      ferromancer.runBlockedAddresses = [ "10.0.2.2" "fec0::2" ];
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

    # qemu runs as the unprivileged microvm user.
    systemd.services."microvm@ferro".serviceConfig.AmbientCapabilities =
      lib.mkIf (cfg.port < 1024) [ "CAP_NET_BIND_SERVICE" ];
  };
}
