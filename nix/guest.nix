# Inside the Ferro: Gitea on Postgres. Everything persistent lives under /state,
# which the host mounts from the state volume; the rest of the guest is wiped on restart.
{ lib, ... }:
{
  services.postgresql = {
    enable = true;
    dataDir = "/state/postgres";
    # Unix socket only: Runs reach the gateway through pasta, so TCP here would expose it.
    enableTCPIP = false;
    settings.listen_addresses = lib.mkForce "";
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
      ROOT_URL = "http://localhost:3000/"; # ticket 04 moves this to the /gitea/ sub-path
    };
  };

  system.stateVersion = "26.05";
}
