# Inside the Ferro: Gitea and the Ferromancer backend on Postgres behind nginx. Everything persistent lives under
# /state, which the host mounts from the state volume; the rest of the guest is wiped on restart.
{ lib, config, pkgs, ... }:
let
  cfg = config.ferromancer;
  gitea = config.services.gitea.package;
  # Non-secret config the backend reads at start.
  configFile = pkgs.writeText "ferromancer.json" (builtins.toJSON {
    operator = cfg.operator.username;
    inherit (cfg) org agents;
  });
  api = "http://127.0.0.1:3000/api"; # what nginx forwards, minus the /gitea prefix
  # Idempotent: converges the Operator admin (and its password) and the org. Runs as the gitea user.
  # ponytail: the password is briefly in the gitea CLI argv (no file option); email/admin-flag drift is not repaired.
  bootstrap = pkgs.writeShellApplication {
    name = "ferromancer-bootstrap";
    runtimeInputs = [ pkgs.curl gitea ];
    text = ''
      until curl -sf ${api}/healthz >/dev/null; do sleep 1; done
      pw=$(cat "$CREDENTIALS_DIRECTORY/operator-password")
      gitea admin user create --admin --must-change-password=false \
        --username ${lib.escapeShellArg cfg.operator.username} --email ${lib.escapeShellArg cfg.operator.email} --password "$pw" \
        || gitea admin user change-password --must-change-password=false \
        --username ${lib.escapeShellArg cfg.operator.username} --password "$pw"
      # curl -K - keeps the credentials out of argv.
      call() { printf 'user = "%s:%s"\n' ${lib.escapeShellArg cfg.operator.username} "$pw" | curl -sS -K - -H 'Content-Type: application/json' "$@"; }
      if [ "$(call -o /dev/null -w '%{http_code}' ${api}/v1/orgs/${lib.escapeShellArg cfg.org})" = 404 ]; then
        call -f -o /dev/null -d ${lib.escapeShellArg (builtins.toJSON { username = cfg.org; })} ${api}/v1/orgs
      fi
    '';
  };
in
{
  options.ferromancer.rootUrl = lib.mkOption {
    type = lib.types.str;
    default = "http://localhost/gitea/";
    description = "Public URL of Gitea, sub-path included. Set by the host module.";
  };
  options.ferromancer.org = lib.mkOption {
    type = lib.types.str;
    default = "ferro";
    description = "Gitea organisation that holds the Ferro's repositories.";
  };
  options.ferromancer.operator = {
    username = lib.mkOption { type = lib.types.str; };
    email = lib.mkOption { type = lib.types.str; };
    passwordFile = lib.mkOption {
      type = lib.types.str; # a string, never a path: it must not be copied into the Nix store
      description = "Guest path of a file holding the Operator's Gitea password. Only the bootstrap unit can read it.";
    };
  };
  options.ferromancer.agents = lib.mkOption {
    default = { };
    description = "The Agents; each becomes a Gitea Bot account.";
    type = lib.types.attrsOf (import ./agent.nix { inherit lib; });
  };
  options.ferromancer.providers = lib.mkOption {
    default = { };
    description = "Model providers. Each key file's guest path is handed to the Ferromancer service as credential provider-<name>.";
    type = lib.types.attrsOf (lib.types.submodule {
      options.apiKeyFile = lib.mkOption { type = lib.types.str; }; # a string, never a path: no store copy
    });
  };
  options.ferromancer.package = lib.mkOption {
    type = lib.types.package;
    description = "The Ferromancer backend binary. Set by the host module.";
  };

  config = {
    services.postgresql = {
      enable = true;
      dataDir = "/state/postgres";
      # Unix socket only: Runs reach the gateway through pasta, so TCP here would expose it.
      enableTCPIP = false;
      settings.listen_addresses = lib.mkForce "";
      ensureDatabases = [ "ferromancer" ];
      ensureUsers = [{ name = "ferromancer"; ensureDBOwnership = true; }];
    };

    # Nothing else depends on this unit: Gitea and Postgres stay up if it stops or crashes.
    users.users.ferromancer = { isSystemUser = true; group = "ferromancer"; };
    users.groups.ferromancer = { };
    systemd.services.ferromancer = {
      wantedBy = [ "multi-user.target" ];
      wants = [ "postgresql.target" ];
      after = [ "postgresql.target" ];
      environment.FERRO_CONFIG = configFile;
      environment.DATABASE_URL = "postgres://ferromancer@localhost/ferromancer?host=/run/postgresql"; # socket wins over host; peer auth
      serviceConfig = {
        ExecStart = lib.getExe config.ferromancer.package;
        User = "ferromancer";
        # The share's files are root-owned and 0400; systemd reads them and gives this unit alone a private copy.
        # ponytail: a missing file fails the unit; make that per-Agent health when providers are consumed (ticket 16).
        LoadCredential = [ "operator-password:${cfg.operator.passwordFile}" ]
          ++ lib.mapAttrsToList (n: p: "provider-${n}:${p.apiKeyFile}") cfg.providers;
        Restart = "on-failure";
        RestartSec = 2;
      };
    };

    # A fresh state volume is empty; postgres's mount namespace needs its dir to exist.
    systemd.tmpfiles.rules = [ "d /state/postgres 0700 postgres postgres -" ];

    services.gitea = {
      enable = true;
      stateDir = "/state/gitea";
      database = {
        type = "postgres";
        createDatabase = true;
        socket = "/run/postgresql";
      };
      settings.server = {
        HTTP_ADDR = "127.0.0.1";
        HTTP_PORT = 3000;
        ROOT_URL = config.ferromancer.rootUrl;
        PUBLIC_URL_DETECTION = "never"; # never trust the Host header
      };
      settings.admin.DISABLE_REGULAR_ORG_CREATION = true;
      settings.repository.ALLOW_FORK_WITHOUT_MAXIMUM_LIMIT = false; # forks then count against max_repo_creation (0)
    };

    # Not wanted by or ordered before Gitea: a failed bootstrap never takes Gitea down.
    systemd.services.ferromancer-bootstrap = {
      wantedBy = [ "multi-user.target" ];
      wants = [ "gitea.service" ];
      after = [ "gitea.service" ];
      environment = { inherit (config.systemd.services.gitea.environment) GITEA_WORK_DIR GITEA_CUSTOM; };
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        User = "gitea";
        LoadCredential = "operator-password:${cfg.operator.passwordFile}";
        ExecStart = lib.getExe bootstrap;
      };
    };

    services.nginx = {
      enable = true;
      recommendedProxySettings = true;
      commonHttpConfig = ''
        map $request_uri $gitea_path { default ""; ~^/gitea(?<p>/.*)$ $p; }
      '';
      clientMaxBodySize = "0"; # git pushes can be big
      virtualHosts."_" = {
        default = true;
        extraConfig = "absolute_redirect off;"; # the forwarded port is not the guest's port 80
        locations."/".proxyPass = "http://127.0.0.1:8080";
        locations."= /gitea".return = "301 /gitea/";
        # Strip /gitea but proxy the raw request URI, so %2F and friends stay escaped (ADR 0003).
        locations."/gitea/".extraConfig = ''
          if ($gitea_path = "") { return 400; }
          proxy_pass http://127.0.0.1:3000$gitea_path;
        '';
      };
    };
    networking.firewall.allowedTCPPorts = [ 80 ];

    system.stateVersion = "26.05";
  };
}
