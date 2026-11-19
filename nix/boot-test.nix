{ self, pkgs }:
pkgs.testers.runNixOSTest {
  name = "ferro-boot";
  nodes.ferro = {
    imports = [ self.nixosModules.guest ];
    # What the virtiofs share looks like in the guest: sops-style root-owned 0400 files.
    systemd.tmpfiles.rules = [
      "d /run/host-secrets 0751 root root -"
      "f /run/host-secrets/op 0400 root root - hunter2hunter2"
      "f /run/host-secrets/anthropic 0400 root root - sk-test"
    ];
    users.users.pool1 = { isNormalUser = true; };
    ferromancer.operator = { username = "op"; email = "op@example.com"; passwordFile = "/run/host-secrets/op"; };
    ferromancer.agents = {
      boss = { role = "owner"; description = "owns"; model = "anthropic/m"; };
      dev = { role = "implementer"; description = "builds"; model = "anthropic/m"; reportsTo = "boss"; };
    };
    ferromancer.providers.anthropic.apiKeyFile = "/run/host-secrets/anthropic";
    ferromancer.package = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
    # Mimic the microVM: tmpfs root, one persistent state disk (vda, as there is no root disk).
    virtualisation.diskImage = null;
    virtualisation.emptyDiskImages = [ 512 ];
    environment.systemPackages = [ pkgs.git pkgs.curl ];
    virtualisation.fileSystems."/state" = { device = "/dev/vda"; fsType = "ext4"; autoFormat = true; };
  };
  testScript = { nodes, ... }: ''
    ferro.wait_for_unit("gitea.service")
    ferro.wait_for_unit("nginx.service")
    ferro.wait_for_open_port(80)
    ferro.succeed("curl -sf http://127.0.0.1/gitea/api/healthz")

    # Pinned URL: the page links and loads its assets under /gitea/, whatever the Host header says.
    ferro.succeed("curl -sf -H 'Host: evil.example' -o /tmp/home.html http://127.0.0.1/gitea/")
    ferro.succeed("grep -q 'href=\"/gitea/' /tmp/home.html")
    ferro.fail("grep -q evil.example /tmp/home.html")
    ferro.succeed("curl -sf -o /dev/null http://127.0.0.1$(grep -o '/gitea/assets/[^\"]*\\.css' /tmp/home.html | head -1)")

    # Ferromancer serves / and has applied its migrations; a restart re-runs them as a no-op.
    ferro.wait_for_unit("ferromancer.service")
    ferro.succeed("curl -sf http://127.0.0.1/ | grep -q Ferromancer")
    count = "sudo -u ferromancer psql -d ferromancer -Atc 'select count(*), max(installed_on) from _sqlx_migrations'"
    before = ferro.succeed(count)
    assert before.startswith("2|"), before  # 0001 + 0002
    ferro.systemctl("restart ferromancer")
    ferro.wait_for_open_port(8080)
    assert ferro.succeed(count) == before

    # Gitea does not depend on it: stopped or crashed, / is a 502 and Gitea still answers.
    ferro.systemctl("stop ferromancer")
    ferro.succeed("test $(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1/) = 502")
    ferro.succeed("curl -sf http://127.0.0.1/gitea/api/healthz")
    ferro.systemctl("start ferromancer")
    ferro.wait_for_open_port(8080)
    ferro.succeed("systemctl kill -s KILL ferromancer")
    ferro.succeed("curl -sf http://127.0.0.1/gitea/api/healthz")
    ferro.wait_until_succeeds("curl -sf http://127.0.0.1/ | grep -q Ferromancer")  # Restart=on-failure

    ferro.succeed("curl -sI http://127.0.0.1/gitea | grep -qi '^location: /gitea/'")

    # Gitea runs on Postgres, which is reachable by socket only.
    ferro.succeed("ls /run/postgresql/.s.PGSQL.5432")
    ferro.fail("ss -ltn | grep -q ':5432'")
    ferro.succeed("sudo -u gitea psql -d gitea -c 'select count(*) from repository'")

    # Each Agent is a restricted Bot account whose stored token works; only the owner may create repos.
    tok = "sudo -u ferromancer psql -d ferromancer -Atc \"select token from agent_tokens where agent='{}'\""
    ferro.wait_until_succeeds(tok.format("dev") + " | grep -q .")
    ferro.wait_until_succeeds(tok.format("boss") + " | grep -q .")
    tokens_before = ferro.succeed(tok.format("dev") + "; " + tok.format("boss"))
    bot = lambda n, path, data: f"curl -s -o /dev/null -w '%{{http_code}}' -H \"Authorization: token $({tok.format(n)})\" -H 'Content-Type: application/json' http://127.0.0.1/gitea/api/v1{path} -d '{data}'"
    ferro.succeed(bot("dev", "/user/repos", '{"name":"nope"}') + " | grep -q 403")
    ferro.succeed(bot("boss", "/user/repos", '{"name":"mine"}') + " | grep -q 201")
    ferro.succeed("curl -sf -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/admin/users | grep -o '\"login\":\"dev\"[^}]*' | grep -q '\"restricted\":true'")
    ferro.systemctl("restart ferromancer")  # idempotent: nothing new, tokens reused
    ferro.wait_for_open_port(8080)
    ferro.sleep(5)
    assert ferro.succeed(tok.format("dev") + "; " + tok.format("boss")) == tokens_before
    ferro.succeed(bot("dev", "/user/repos", '{"name":"nope"}') + " | grep -q 403")

    # Secrets: the service reads its credentials; a pool user can read neither the files nor the service's copies.
    ferro.succeed("sudo -u ferromancer grep -q sk-test /run/credentials/ferromancer.service/provider-anthropic")
    ferro.fail("sudo -u pool1 cat /run/host-secrets/op /run/host-secrets/anthropic")
    ferro.fail("sudo -u pool1 cat /run/credentials/ferromancer.service/provider-anthropic")
    ferro.fail("sudo -u gitea cat /run/host-secrets/anthropic")

    # Bootstrap made the Operator an admin who can log in, plus the org; only admins may make more.
    ferro.wait_for_unit("ferromancer-bootstrap.service")
    ferro.succeed("curl -sf -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/user | grep -q '\"is_admin\":true'")
    org = "curl -sf http://127.0.0.1/gitea/api/v1/orgs/ferro"
    org_before = ferro.succeed(org)
    ferro.systemctl("restart ferromancer-bootstrap")  # second run: no error, nothing changes
    assert ferro.succeed(org) == org_before
    ferro.succeed("curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' http://127.0.0.1/gitea/api/v1/admin/users -d '{\"username\":\"u\",\"email\":\"u@example.com\",\"password\":\"hunter2hunter2\",\"must_change_password\":false}'")
    ferro.succeed("test $(curl -s -o /dev/null -w '%{http_code}' -u u:hunter2hunter2 -H 'Content-Type: application/json' http://127.0.0.1/gitea/api/v1/orgs -d '{\"username\":\"x\"}') = 403")

    # Clone, push and fetch through the sub-path, including an escaped branch name.
    api = "curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' http://127.0.0.1/gitea/api/v1"
    ferro.succeed(api + "/user/repos -d '{\"name\":\"r\",\"auto_init\":true,\"default_branch\":\"main\"}' | grep -q '\"clone_url\":\"http://localhost/gitea/op/r.git\"'")
    git = "git -c user.name=t -c user.email=t@example.com"
    url = "http://op:hunter2hunter2@127.0.0.1/gitea/op/r.git"
    ferro.succeed(f"cd /tmp && git clone {url} a && cd a && git checkout -b feature/x && echo hi > f && git add f && {git} commit -m f && git push origin feature/x")
    ferro.succeed(api + "/repos/op/r/branches/feature%2Fx | grep -q '\"name\":\"feature/x\"'")
    # %2F must reach Gitea still escaped: owner "op/r" is not a user (a decoded slash would find op's repo r).
    ferro.succeed("test $(curl -s -o /dev/null -w '%{http_code}' -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/repos/op%2Fr/branches) = 404")
    ferro.succeed("test $(curl -s -o /dev/null -w '%{http_code}' -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/repos/op/r/branches) = 200")
    ferro.succeed(f"cd /tmp && git clone -b feature/x {url} b && cat b/f")
    ferro.succeed(f"cd /tmp/a && echo more >> f && {git} commit -am g && git push origin feature/x && cd /tmp/b && git pull -q && grep -q more f")

    # State survives a restart, everything else does not.
    ferro.succeed("touch /state/marker /root-marker")
    ferro.shutdown()
    ferro.start()
    ferro.wait_for_unit("gitea.service")
    ferro.wait_for_open_port(80)
    ferro.succeed("test -e /state/marker")
    ferro.fail("test -e /root-marker")
    ferro.wait_for_unit("ferromancer-bootstrap.service")  # second boot
    ferro.succeed("curl -sf -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/user")
    assert ferro.succeed(org) == org_before
  '';
}
