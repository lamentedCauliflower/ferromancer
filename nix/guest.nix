# Inside the Ferro: Gitea and the Ferromancer backend on Postgres behind nginx. Everything persistent lives under
# /state, which the host mounts from the state volume; the rest of the guest is wiped on restart.
{ lib, config, ... }:
{
  options.ferromancer.rootUrl = lib.mkOption {
    type = lib.types.str;
    default = "http://localhost/gitea/";
    description = "Public URL of Gitea, sub-path included. Set by the host module.";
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
      environment.DATABASE_URL = "postgres://ferromancer@localhost/ferromancer?host=/run/postgresql"; # socket wins over host; peer auth
      serviceConfig = {
        ExecStart = lib.getExe config.ferromancer.package;
        User = "ferromancer";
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
