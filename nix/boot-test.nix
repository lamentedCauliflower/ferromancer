{ self, pkgs }:
pkgs.testers.runNixOSTest {
  name = "ferro-boot";
  nodes.ferro = {
    imports = [ self.nixosModules.guest ];
    # Mimic the microVM: tmpfs root, one persistent state disk (vda, as there is no root disk).
    virtualisation.diskImage = null;
    virtualisation.emptyDiskImages = [ 512 ];
    virtualisation.fileSystems."/state" = { device = "/dev/vda"; fsType = "ext4"; autoFormat = true; };
  };
  testScript = { nodes, ... }: ''
    ferro.wait_for_unit("gitea.service")
    ferro.wait_for_open_port(3000)
    ferro.succeed("curl -sf http://127.0.0.1:3000/api/healthz")

    # Gitea runs on Postgres, which is reachable by socket only.
    ferro.succeed("ls /run/postgresql/.s.PGSQL.5432")
    ferro.fail("ss -ltn | grep -q ':5432'")
    ferro.succeed("sudo -u gitea psql -d gitea -c 'select count(*) from repository'")

    # State survives a restart, everything else does not.
    ferro.succeed(
        "su -l gitea -c 'GITEA_WORK_DIR=/state/gitea ${nodes.ferro.services.gitea.package}/bin/gitea admin user create "
        "--username op --email op@example.com --password hunter2hunter2'"
    )
    ferro.succeed("touch /state/marker /root-marker")
    ferro.shutdown()
    ferro.start()
    ferro.wait_for_unit("gitea.service")
    ferro.wait_for_open_port(3000)
    ferro.succeed("test -e /state/marker")
    ferro.fail("test -e /root-marker")
    ferro.succeed("curl -sf http://127.0.0.1:3000/api/v1/users/op")
  '';
}
