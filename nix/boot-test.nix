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
    api=http://127.0.0.1:3000/api/v1/repos/$repo/pulls/2
    # In rw the first review asks for changes (the branch has no fixed.txt yet, the Rework adds it); the next approves.
    if [ "$repo" = ferro/rw ] && [ ! -e fixed.txt ]; then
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
    tok=$(sed 's|^[^:]*://[^:]*:\([^@]*\)@.*|\1|' ~/.git-credentials)
    repo=$(git remote get-url origin | sed 's|.*/\(ferro/.*\)\.git|\1|')
    h="Authorization: token $tok"
    if [ "$(git config user.name)" = rev ] || [ "$(git config user.name)" = rev2 ]; then
      ${review}
      exit 0
    fi
    if [ "$repo" = ferro/rw ]; then  # a Rework: the detached head gets the fix, pushed to the pull request's branch, and the reviewer is asked again
      echo fixed > fixed.txt && git add fixed.txt && git commit -qm fix && git push -q origin HEAD:feat \
        && curl -sf -H "$h" -H 'Content-Type: application/json' http://127.0.0.1:3000/api/v1/repos/$repo/pulls/2/requested_reviewers -d '{"reviewers":["rev"]}' >/dev/null && echo reworked
      exit 0
    fi
    echo hello > fake.txt && git checkout -q -b fake-work && git add fake.txt && git commit -qm fake && git push -q origin fake-work
    api=http://127.0.0.1:3000/api/v1/repos/ferro/r2/issues/2
    curl -sf -H "$h" -H 'Content-Type: application/json' $api/comments -d '{"body":"fake pi was here"}'
    curl -sf -H "$h" -H 'Content-Type: application/json' -X PATCH $api -d '{"state":"closed"}'
  '';
  py = "${pkgs.python3}/bin/python3";
  # Every Run of the fake Pi plays this: who am I, was my home empty, can I read the other Run's home, what do I see on
  # the network, what do I leave in /tmp, /var/tmp, /dev/shm and SysV IPC, and what is there afterwards.
  # In the middle it waits while /run/hold exists (not /tmp: that is private to the Run), which is how the test keeps
  # Runs (and so Workspaces) busy.
  script = pkgs.writeText "fake-pi-script.json" (builtins.toJSON [ [
    { bash = "id -un"; }
    { bash = "ls -A $HOME | wc -l"; }
    # The Pi at work for a while: Runs stay observable as running, and the two started together overlap.
    { bash = "echo mine > $HOME/mine; sleep 3"; }
    { bash = ''for d in /home/pool*; do [ "$d" = "$HOME" ] || cat $d/mine; done 2>&1''; }
    { bash = "echo $XDG_RUNTIME_DIR"; }
    { bash = taskRun; }
    # Each Run serves its own name on 4000, the same port in every Run, and on 4000 + its pool number.
    { bash = ''
      who=$(basename $XDG_RUNTIME_DIR); echo $who > $HOME/who
      for p in 4000 400''${who#pool}; do ${py} -m http.server $p -d $HOME >/dev/null 2>&1 & done
      for i in $(seq 100); do curl -sf -m 1 -o /dev/null http://127.0.0.1:4000/who && break; sleep 0.1; done  # until it answers
      echo "own=$(curl -s -m 3 http://127.0.0.1:4000/who)"
      echo "internet=$(curl -s -m 5 http://outside:8000/)"
      echo "gitea=$(curl -s -m 3 -o /dev/null -w '%{http_code}' http://127.0.0.1:3000/api/healthz)"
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
in
pkgs.testers.runNixOSTest {
  name = "ferro-boot";
  # Stands in for the internet: a host outside the guest that a Run must reach.
  nodes.outside = { pkgs, ... }: {
    networking.firewall.allowedTCPPorts = [ 8000 ];
    systemd.services.http = {
      wantedBy = [ "multi-user.target" ];
      script = "${pkgs.python3}/bin/python3 -m http.server 8000 -d ${pkgs.writeTextDir "index.html" "hello-internet"}";
    };
    environment.systemPackages = [ pkgs.curl ];
  };
  # Stands in for the hypervisor's host, which a user-mode gateway forwards to: a Run must not reach it.
  nodes.fakehost = { pkgs, ... }: {
    networking.firewall.allowedTCPPorts = [ 8000 ];
    systemd.services.http = {
      wantedBy = [ "multi-user.target" ];
      script = "${pkgs.python3}/bin/python3 -m http.server 8000 -d ${pkgs.writeTextDir "index.html" "hello-host"}";
    };
    environment.systemPackages = [ pkgs.curl ];
  };
  nodes.ferro = { nodes, ... }: {
    imports = [ self.nixosModules.guest ];
    ferromancer.runBlockedAddresses = [ nodes.fakehost.networking.primaryIPAddress ];
    # What the virtiofs share looks like in the guest: sops-style root-owned 0400 files.
    systemd.tmpfiles.rules = [
      "d /run/host-secrets 0751 root root -"
      "f /run/host-secrets/op 0400 root root - hunter2hunter2"
      "f /run/host-secrets/anthropic 0400 root root - sk-test"
      "f /run/host-secrets/other 0400 root root - sk-other"
    ];
    ferromancer.maxConcurrentRuns = 2;
    ferromancer.chatIdleSeconds = 30; # long enough for the chat sections above to finish a turn and send the next message in time
    ferromancer.pi.command = [ "${pkgs.coreutils}/bin/env" "FAKE_PI_SCRIPT=${script}" "${package}/bin/fake-pi" ];
    ferromancer.operator = { username = "op"; email = "op@example.com"; passwordFile = "/run/host-secrets/op"; };
    ferromancer.agents = {
      boss = { role = "owner"; description = "owns"; model = "anthropic/m"; chat.enable = true; };
      dev = { role = "implementer"; description = "builds"; model = "anthropic/m"; reportsTo = "boss"; thinking = "high"; prompt = "DEV-PROMPT"; tools.exclude = [ "bash" ];
        skills = [ { builtin = "ferro-placeholder"; } { inline = { name = "hi"; text = "---\nname: hi\ndescription: Say hi.\n---\nHi.\n"; }; } ]; };
      rev = { role = "reviewer"; description = "reviews"; model = "other/m"; reportsTo = "boss"; prompt = "REV-PROMPT"; };
      rev2 = { role = "reviewer"; description = "reviews before rev"; model = "other/m"; reportsTo = "boss"; };
      plan = { role = "planner"; description = "plans"; model = "anthropic/m"; reportsTo = "boss"; };
      squat = { role = "implementer"; description = "has its name taken"; model = "anthropic/m"; reportsTo = "boss"; };
      ghoul = { role = "implementer"; description = "is made unhealthy"; model = "anthropic/m"; reportsTo = "boss"; };
      capped = { role = "implementer"; description = "has a tiny daily cost cap"; model = "anthropic/m"; reportsTo = "boss"; dailyCostCap = 0.0005; };
      nokey = { role = "implementer"; description = "its provider's key file is missing"; model = "gone/m"; reportsTo = "boss"; };
      badmodel = { role = "implementer"; description = "its model is not the provider's"; model = "anthropic/nope"; reportsTo = "boss"; };
    };
    systemd.services.ferromancer.environment.FERRO_SWEEP_SECS = "2";
    ferromancer.providers.anthropic.apiKeyFile = "/run/host-secrets/anthropic";
    ferromancer.providers.other.apiKeyFile = "/run/host-secrets/other";
    ferromancer.providers.gone.apiKeyFile = "/run/host-secrets/gone"; # never created
    # The test's providers and models are made up, so Pi's real catalogue would call them unknown.
    ferromancer.pi.models = pkgs.writeText "models.json" (builtins.toJSON { anthropic = [ "m" ]; other = [ "m" ]; gone = [ "m" ]; });
    ferromancer.package = package;
    # Mimic the microVM: tmpfs root, one persistent state disk (vda, as there is no root disk).
    virtualisation.diskImage = null;
    virtualisation.emptyDiskImages = [ 512 ];
    environment.systemPackages = [ pkgs.git pkgs.curl ];
    virtualisation.fileSystems."/state" = { device = "/dev/vda"; fsType = "ext4"; autoFormat = true; };
  };
  testScript = { nodes, ... }: ''
    import json
    import re
    import shlex

    prompts = ${builtins.toJSON (lib.genAttrs [ "base" "owner" "planner" "implementer" "reviewer" ] (n: builtins.readFile ./prompts/${n}.md))}

    fakehost_ip = "${nodes.fakehost.networking.primaryIPAddress}"
    outside_ip = "${nodes.outside.networking.primaryIPAddress}"

    outside.wait_for_unit("http.service")
    fakehost.wait_for_unit("http.service")
    ferro.wait_for_unit("gitea.service")
    ferro.wait_for_unit("nginx.service")
    ferro.wait_for_open_port(80)
    ferro.succeed("curl -sf http://127.0.0.1/gitea/api/healthz")

    # Pinned URL: the page links and loads its assets under /gitea/, whatever the Host header says.
    ferro.succeed("curl -sf -H 'Host: evil.example' -o /tmp/home.html http://127.0.0.1/gitea/user/login")
    ferro.succeed("grep -q 'href=\"/gitea/' /tmp/home.html")
    ferro.fail("grep -q evil.example /tmp/home.html")
    ferro.succeed("curl -sf -o /dev/null http://127.0.0.1$(grep -o '/gitea/assets/[^\"]*\\.css' /tmp/home.html | head -1)")

    # Ferromancer serves / and has applied its migrations; a restart re-runs them as a no-op.
    ferro.wait_for_unit("ferromancer.service")
    ferro.succeed("test $(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1/) = 303")  # served, but behind the login
    count = "sudo -u ferromancer psql -d ferromancer -Atc 'select count(*), max(installed_on) from _sqlx_migrations'"
    before = ferro.succeed(count)
    assert before.startswith("12|"), before  # 0001 to 0012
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
    ferro.wait_until_succeeds("test $(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1/) = 303")  # Restart=on-failure

    ferro.succeed("curl -sI http://127.0.0.1/gitea | grep -qi '^location: /gitea/'")

    # Gitea runs on Postgres, which is reachable by socket only.
    ferro.succeed("ls /run/postgresql/.s.PGSQL.5432")
    ferro.fail("ss -ltn | grep -q ':5432'")
    ferro.succeed("sudo -u gitea psql -d gitea -c 'select count(*) from repository'")

    # Each Agent is a restricted Bot account whose stored token works; none has a personal repo quota.
    tok = "sudo -u ferromancer psql -d ferromancer -Atc \"select token from agent_tokens where agent='{}'\""
    agents = ["dev", "boss", "plan", "rev", "rev2"]
    for n in agents:
        ferro.wait_until_succeeds(tok.format(n) + " | grep -q .")
    tokens_before = ferro.succeed("; ".join(tok.format(n) for n in agents))
    gitea = "http://127.0.0.1/gitea/api/v1"
    psql = "sudo -u ferromancer psql -d ferromancer -Atc"
    health = lambda n: f"{psql} \"select healthy || ':' || coalesce(reason, 'none') from agents_state where agent = '{n}'\""
    # Every Agent is a true Gitea Bot, whatever else it is: no password, no login. Gitea refuses to give a Bot one.
    for n in agents + ["squat", "ghoul"]:
        ferro.wait_until_succeeds(f"curl -sf -u op:hunter2hunter2 {gitea}/users/{n} | grep -q '\"type\":\"Bot\"'")
    for n in agents:
        ferro.fail(f"curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' {gitea}/admin/users/{n} -X PATCH -d '{{\"password\":\"agent-pass-123\"}}'")
    # Their tokens, by id: a restart must not make or replace any.
    held = lambda: [(n, t["id"]) for n in agents for t in json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/users/{n}/tokens"))]
    held_before = held()
    bot = lambda n, path, data=None: f"curl -s -o /dev/null -w '%{{http_code}}' -H \"Authorization: token $({tok.format(n)})\" -H 'Content-Type: application/json' {gitea}{path}" + (f" -d '{data}'" if data else "")
    for n in agents:
        ferro.succeed(bot(n, "/user/repos", '{"name":"nope"}') + " | grep -q 403")

    # Roles are Gitea teams: only the owner creates repos (in the org), planners cannot open pull requests
    # (API or AGit), and every Agent already sees the new repo.
    ferro.succeed(bot("dev", "/orgs/ferro/repos", '{"name":"nope"}') + " | grep -q 403")
    ferro.succeed(bot("plan", "/orgs/ferro/repos", '{"name":"nope"}') + " | grep -q 403")
    ferro.succeed(bot("boss", "/orgs/ferro/repos", '{"name":"r1","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
    for n in agents:
        ferro.succeed(bot(n, "/repos/ferro/r1") + " | grep -q 200")
    ferro.succeed(bot("boss", "/repos/ferro/r1/branches", '{"new_branch_name":"b"}') + " | grep -q 201")
    ferro.succeed(bot("boss", "/repos/ferro/r1/contents/f", '{"branch":"b","content":"aGk="}') + " | grep -q 201")
    pr = '{"head":"b","base":"main","title":"t"}'
    ferro.succeed(bot("plan", "/repos/ferro/r1/pulls", pr) + " | grep -q 403")
    ferro.succeed(bot("dev", "/repos/ferro/r1/pulls", pr) + " | grep -q 201")
    agit = lambda n: f"cd /tmp && rm -rf agit-{n} && git clone -q http://{n}:$({tok.format(n)})@127.0.0.1/gitea/ferro/r1.git agit-{n} && cd agit-{n} && echo {n} > {n} && git add {n} && git -c user.name=t -c user.email=t@example.com commit -qm {n} && git push origin HEAD:refs/for/main -o topic={n}"
    ferro.fail(agit("plan"))
    ferro.succeed(agit("dev"))  # control: the same push works for an implementer

    # Nothing is readable without signing in: pages go to the login form, the API says 401 or 403, and the Operator still gets in.
    ferro.succeed(bot("boss", "/repos/ferro/r1/issues", '{"title":"i"}') + " | grep -q 201")
    anon = lambda path: f"curl -s -o /dev/null -w '%{{http_code}} %{{redirect_url}}' http://127.0.0.1/gitea{path}"
    for page in ["/ferro/r1", "/ferro/r1/issues/3", "/ferro/r1/pulls/1", "/explore/repos", "/ferro"]:
        ferro.succeed(anon(page) + " | grep -q '^303 .*/user/login'")
    for path in ["/repos/ferro/r1", "/repos/ferro/r1/issues/3", "/repos/ferro/r1/pulls/1", "/repos/search", "/orgs/ferro", "/users/boss", "/user"]:
        ferro.succeed(anon("/api/v1" + path) + " | grep -qE '^40[13] '")
        ferro.succeed(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}{path}) = 200")  # the Operator is unaffected
    ferro.fail("curl -sf 'http://127.0.0.1/gitea/ferro/r1.git/info/refs?service=git-upload-pack'")  # no anonymous clone
    ferro.succeed("curl -sf -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/orgs/ferro | grep -q '\"visibility\":\"private\"'")

    # The UI needs a session from the Gitea login, and only Gitea admins get one. Browsers (curl here) use the pinned URL's host.
    ui = "http://localhost"
    app_file = "/state/ferromancer-oauth/app.json"
    oauth_apps = "sudo -u gitea psql -d gitea -Atc \"select count(*) from oauth2_application where name = 'ferromancer'\""
    ferro.wait_for_unit("ferromancer-bootstrap.service")
    # Bootstrap registered one application; its secret is readable by the backend and nobody else; a re-run keeps it.
    assert ferro.succeed(oauth_apps).strip() == "1"
    assert ferro.succeed(f"stat -c '%a %U:%G' {app_file}").strip() == "640 gitea:ferromancer"
    ferro.succeed(f"sudo -u ferromancer cat {app_file}")
    ferro.fail(f"sudo -u pool1 cat {app_file}")
    app_before = ferro.succeed(f"cat {app_file}")
    ferro.systemctl("restart ferromancer-bootstrap")
    assert ferro.succeed(oauth_apps).strip() == "1"
    assert ferro.succeed(f"cat {app_file}") == app_before
    # Gitea shows the secret once: with the file lost the application is replaced, not duplicated.
    ferro.succeed(f"rm {app_file}")
    ferro.systemctl("restart ferromancer-bootstrap")
    assert ferro.succeed(oauth_apps).strip() == "1"
    assert ferro.succeed(f"cat {app_file}") != app_before

    # Signed out: the UI redirects to the login and the API says 401.
    code = lambda jar, url, more="": ferro.succeed(f"curl -s -b {jar} -c {jar} {more} -o /dev/null -w '%{{http_code}} %{{redirect_url}}' '{url}'").strip()
    for path in ["/", "/runs/123", "/assets/x.js"]:
        assert code("/tmp/anon", ui + path) == f"303 {ui}/auth/login", path
    for path in ["/api/me", "/api/runs"]:
        assert code("/tmp/anon", ui + path).startswith("401"), path

    def sign_in(jar, user, password):
        """The browser's side of the flow; returns what the backend's callback answered. This Gitea has no CSRF token to fetch: it refuses cross-origin browsers instead, and curl is not one."""
        authorize = code(jar, ui + "/auth/login").split(" ")[1]
        assert authorize.startswith(ui + "/gitea/login/oauth/authorize?"), authorize
        form = f"--data-urlencode user_name={user} --data-urlencode password={password}"
        assert code(jar, ui + "/gitea/user/login", form).startswith("303 ")
        status, _, callback = code(jar, authorize).partition(" ")
        if status == "200":  # the first time, Gitea asks the user to authorize the application
            state = authorize.split("state=")[1].split("&")[0]
            form = f"--data-urlencode client_id={json.loads(ferro.succeed('cat ' + app_file))['client_id']} --data-urlencode redirect_uri={ui}/auth/callback --data-urlencode state={state} -d granted=true -d scope= -d nonce="
            status, _, callback = code(jar, ui + "/gitea/login/oauth/grant", form).partition(" ")
        assert status == "303" and callback.startswith(ui + "/auth/callback?code="), (status, callback)
        return code(jar, callback)

    # Only admins get a session. Turn dev back into an ordinary user with a known password (the `bots.invalid` email still
    # marks it as ours): it signs in to Gitea but is refused a session here.
    patch = lambda n, body: f"curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' {gitea}/admin/users/{n} -X PATCH -d '{body}'"
    ferro.succeed(patch("dev", '{"type":"User"}'))
    ferro.succeed(patch("dev", '{"login_name":"dev","source_id":0,"password":"agent-pass-123","must_change_password":false}'))
    assert sign_in("/tmp/agent", "dev", "agent-pass-123").startswith("403")
    assert code("/tmp/agent", ui + "/api/me").startswith("401")
    assert code("/tmp/agent", ui + "/").startswith("303 ")
    ferro.succeed(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u dev:agent-pass-123 {gitea}/user) = 200")
    # The next start converts it back to a Bot, with its token untouched. The password it once had is dead: a Bot cannot
    # sign in with it, on the web or the API.
    ferro.systemctl("restart ferromancer")
    ferro.wait_until_succeeds(f"curl -sf -u op:hunter2hunter2 {gitea}/users/dev | grep -q '\"type\":\"Bot\"'")
    ferro.wait_until_succeeds(health("dev") + " | grep -qx 'true:none'")
    ferro.succeed(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u dev:agent-pass-123 {gitea}/user) = 401")
    ferro.succeed("test $(curl -s -o /dev/null -w '%{http_code}' --data-urlencode user_name=dev --data-urlencode password=agent-pass-123 http://localhost/gitea/user/login) = 200")  # the form again, not a redirect
    assert held() == held_before
    assert ferro.succeed(tok.format("dev")) == tokens_before.splitlines()[0] + "\n"
    # A callback finished by another browser than the one that started it is refused.
    started = code("/tmp/starter", ui + "/auth/login").split(" ")[1]
    assert code("/tmp/other", ui + "/auth/callback?code=x&state=" + started.split("state=")[1].split("&")[0]).startswith("400")

    # The Operator lands in the UI with a session in an HttpOnly cookie.
    assert sign_in("/tmp/op", "op", "hunter2hunter2") == f"303 {ui}/"
    ferro.succeed("grep -q '#HttpOnly_localhost.*ferro_session' /tmp/op")
    assert json.loads(ferro.succeed("curl -sf -b /tmp/op http://localhost/api/me")) == {"login": "op"}
    # The SPA shell: its hashed JS loads, and an unknown client route gets the shell too, with a 200.
    ferro.succeed("curl -sf -b /tmp/op -o /tmp/shell.html http://localhost/ && grep -q 'Ferromancer' /tmp/shell.html && grep -q '<div id=\"root\">' /tmp/shell.html")
    ferro.succeed("curl -sf -b /tmp/op -o /dev/null -w '%{content_type}' http://localhost$(grep -o '/assets/index-[^\"]*\\.js' /tmp/shell.html) | grep -q javascript")
    ferro.succeed("test $(curl -s -b /tmp/op -o /tmp/route.html -w '%{http_code}' http://localhost/runs/123) = 200 && cmp /tmp/shell.html /tmp/route.html")
    assert ferro.succeed("sudo -u ferromancer psql -d ferromancer -Atc \"select string_agg(login, ',') from sessions where login is not null\"").strip() == "op"
    # State changes must come from this origin. A cross-origin POST (or one saying nothing) is refused and the session survives it.
    post = lambda hdr: ferro.succeed(f"curl -s -b /tmp/op -X POST -o /dev/null -w '%{{http_code}}' {hdr} {ui}/auth/logout").strip()
    assert post("-H 'Origin: http://evil.example'") == "403"
    assert post("-H 'Origin: null'") == "403"
    assert post("-H 'Sec-Fetch-Site: cross-site'") == "403"
    assert post("") == "403"
    assert code("/tmp/op", ui + "/api/me").startswith("200")
    # The Operator signs out from the UI (same origin): the cookie is cleared and the old one no longer works.
    cookie = ferro.succeed("awk '$6 == \"ferro_session\" {print $7}' /tmp/op").strip()
    assert post(f"-c /tmp/op -H 'Origin: {ui}'") == "204"
    assert code("/tmp/op", ui + "/api/me").startswith("401")
    assert ferro.succeed(f"curl -s -H 'Cookie: ferro_session={cookie}' -o /dev/null -w '%{{http_code}}' {ui}/api/me").strip() == "401"

    # Pending sign-ins last 10 minutes, and only so many exist at once.
    sql = lambda q: ferro.succeed(f"{psql} \"{q}\"").strip()
    sql("delete from sessions where login is null")
    state = code("/tmp/slow", ui + "/auth/login").split("state=")[1].split("&")[0]
    sql(f"update sessions set created_at = now() - interval '11 minutes' where id = '{state}'")
    assert code("/tmp/slow", ui + f"/auth/callback?code=x&state={state}").startswith("400")  # expired, though the cookie still matches
    assert sql(f"select count(*) from sessions where id = '{state}'") == "1"
    code("/tmp/slow", ui + "/auth/login")  # the next sign-in purges it
    assert sql(f"select count(*) from sessions where id = '{state}'") == "0"
    state = code("/tmp/slow", ui + "/auth/login").split("state=")[1].split("&")[0]
    assert code("/tmp/slow", ui + f"/auth/callback?code=x&state={state}").startswith("500")  # control: a fresh one gets as far as Gitea, which refuses the code
    sql("insert into sessions (id, verifier) select 'fill' || g, 'v' from generate_series(1, 1000) g")
    assert code("/tmp/full", ui + "/auth/login").startswith("503")
    sql("delete from sessions where id like 'fill%'")
    assert code("/tmp/full", ui + "/auth/login").startswith("303")
    sql("delete from sessions where login is null")

    # Admin status is asked of Gitea again once the last check is over an hour old. A fresh session is not asked.
    assert sign_in("/tmp/op", "op", "hunter2hunter2") == f"303 {ui}/"
    sql("update sessions set checked_at = now() - interval '2 hours' where login = 'op'")
    assert code("/tmp/op", ui + "/api/me").startswith("200")  # still an admin: let through, and the check is recorded
    assert sql("select count(*) from sessions where login = 'op' and checked_at > now() - interval '1 minute'") == "1"
    ferro.succeed(f"curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' {gitea}/admin/users -d '{{\"username\":\"second\",\"email\":\"second@example.com\",\"password\":\"hunter2hunter2\",\"must_change_password\":false}}'")
    ferro.succeed(patch("second", '{"login_name":"second","source_id":0,"admin":true}'))
    assert sign_in("/tmp/second", "second", "hunter2hunter2") == f"303 {ui}/"
    assert json.loads(ferro.succeed("curl -sf -b /tmp/second http://localhost/api/me")) == {"login": "second"}
    ferro.succeed(patch("second", '{"login_name":"second","source_id":0,"admin":false}'))
    assert code("/tmp/second", ui + "/api/me").startswith("200")  # not asked yet
    sql("update sessions set checked_at = now() - interval '2 hours' where login = 'second'")
    assert code("/tmp/second", ui + "/api/me").startswith("401")  # demoted: refused, and the session is gone
    assert sql("select count(*) from sessions where login = 'second'") == "0"
    assert sign_in("/tmp/second", "second", "hunter2hunter2").startswith("403")
    assert post("-c /tmp/op -H 'Sec-Fetch-Site: same-origin'") == "204"  # a browser that sends no Origin
    # The ctl socket was never behind the login.
    ferro.succeed("sudo -u ferromancer curl -s --unix-socket /run/ferromancer/ctl.sock -o /dev/null http://x/runs -d '{}' -H 'Content-Type: application/json'")

    # From here to the end one Agent is unhealthy (its email is no longer ours, its token gone), so provisioning runs on
    # every sweep, merges included.
    op = f"curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' {gitea}"
    email = lambda n, e: op + f"/admin/users/{n} -X PATCH -d '{{\"email\":\"{e}\"}}'"
    ferro.wait_until_succeeds(tok.format("ghoul") + " | grep -q .")
    ferro.succeed(email("ghoul", "ghoul@example.com"))
    ferro.succeed(f"{psql} \"delete from agent_tokens where agent = 'ghoul'\"")
    ferro.systemctl("restart ferromancer")
    ferro.wait_until_succeeds(health("ghoul") + " | grep -q '^false:.'")

    # A new repo gets main protected within a sweep; an implementer can neither push to main nor merge, even approved.
    prot = "/repos/ferro/r1/branch_protections/main"
    ferro.wait_until_succeeds(op + prot)
    # Provisioning and the sweep write to Gitea only on drift. Rewriting a protection rule, even unchanged, makes Gitea mark
    # the PR "checking" for a moment and a merge then gets 405; so with nothing drifting, no team, membership or rule is written.
    writes = "journalctl -u gitea --no-pager | grep -cE 'completed (PATCH|PUT|DELETE) /api/v1/(teams/|repos/ferro/r1/branch_protections)'"
    before_writes = ferro.succeed(writes)
    ferro.sleep(6)  # three sweeps (2 s each) go by: nothing is to happen, so there is no state to wait for
    assert ferro.succeed(writes) == before_writes, "a sweep wrote a team, membership or protection rule that was already right"
    ferro.fail("cd /tmp/agit-dev && git push origin HEAD:main")
    merge, ok = '{"Do":"merge"}', " | grep -q '^2'"
    ferro.fail(bot("rev", "/repos/ferro/r1/pulls/1/merge", merge) + ok)  # one approval required
    ferro.succeed(bot("rev", "/repos/ferro/r1/pulls/1/reviews", '{"event":"APPROVED"}') + ok)
    ferro.fail(bot("dev", "/repos/ferro/r1/pulls/1/merge", merge) + ok)  # approved, but not on the merge whitelist
    ferro.succeed(bot("rev", "/repos/ferro/r1/pulls/1/merge", merge) + ok)
    # A team that drifted is put back.
    reviewers = next(t["id"] for t in json.loads(ferro.succeed(op + "/orgs/ferro/teams")) if t["name"] == "role-reviewer")
    ferro.succeed(op + f"/teams/{reviewers} -X PATCH -d '{{\"description\":\"drifted\"}}'")
    ferro.wait_until_succeeds(op + f"/teams/{reviewers} | grep -q 'Agents with the reviewer Role'")
    # No rule survives a sweep, whoever changed it. The operator weakening it is undone.
    std = lambda: op + prot + " | grep -q '\"required_approvals\":1,.*\"block_on_official_review_requests\":true'"
    ferro.succeed(op + prot + " -X PATCH -d '{\"required_approvals\":2,\"block_on_official_review_requests\":false}'")
    ferro.wait_until_succeeds(std())
    # An owner Agent that is a repo admin (as Gitea makes a repo's creator) can weaken or delete the rule ...
    collab = "/repos/ferro/r1/collaborators/boss"
    admin = lambda: op + collab + " -X PUT -d '{\"permission\":\"admin\"}'"
    ferro.wait_until_succeeds(admin() + " && " + bot("boss", prot, '{"required_approvals":0,"enable_push":true}') + " -X PATCH | grep -q '^2'")
    ferro.wait_until_succeeds(std())  # ... but the sweep undoes it, and strips the admin access
    ferro.wait_until_succeeds(admin() + " && " + bot("boss", prot, "") + " -X DELETE | grep -q '^2'")
    ferro.wait_until_succeeds(std())  # recreated
    ferro.wait_until_succeeds(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}{collab}) = 404")
    ferro.succeed(op + prot + " | grep -q '\"enable_push\":false'")
    # Without it, the owner is refused, and can neither push to main nor merge into it, even approved.
    ferro.succeed(bot("boss", prot, '{"required_approvals":0}') + " -X PATCH | grep -q 403")
    ferro.succeed(bot("boss", prot, "") + " -X DELETE | grep -q 403")
    ferro.succeed(bot("rev", "/repos/ferro/r1/pulls/2/reviews", '{"event":"APPROVED"}') + ok)
    ferro.fail(bot("boss", "/repos/ferro/r1/pulls/2/merge", merge) + ok)
    ferro.fail(f"cd /tmp && rm -rf own && git clone -q http://boss:$({tok.format('boss')})@127.0.0.1/gitea/ferro/r1.git own && cd own && echo x > x && git add x && git -c user.name=t -c user.email=t@example.com commit -qm x && git push origin HEAD:main")
    ferro.succeed(bot("boss", "/orgs", '{"username":"x"}') + " | grep -q 403")
    ferro.succeed(bot("dev", "/repos/ferro/r1/forks", '{}') + " | grep -q 403")
    # Tokens carry only their Role's scopes.
    scopes = lambda n: sorted(json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/users/{n}/tokens"))[0]["scopes"])
    assert scopes("plan") == ["read:repository", "read:user", "write:issue"], scopes("plan")
    assert scopes("dev") == ["read:user", "write:issue", "write:repository"], scopes("dev")
    assert scopes("boss") == ["read:user", "write:issue", "write:organization", "write:repository"], scopes("boss")
    ferro.succeed("curl -sf -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/admin/users | grep -o '\"login\":\"dev\"[^}]*' | grep -q '\"restricted\":true'")
    # An Agent in a team that is not its Role's is moved out of it.
    member = f"{reviewers}/members/dev"
    ferro.succeed(op + f"/teams/{member} -X PUT")
    ferro.systemctl("restart ferromancer")  # idempotent: nothing new, tokens reused
    ferro.wait_for_open_port(8080)
    ferro.wait_until_succeeds(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/teams/{member}) = 404")
    ferro.sleep(5)  # two sweeps go by: nothing is to be made or replaced
    assert ferro.succeed("; ".join(tok.format(n) for n in agents)) == tokens_before
    assert held() == held_before  # no token made or replaced
    ferro.succeed(bot("dev", "/user/repos", '{"name":"nope"}') + " | grep -q 403")

    # One failing Agent does not stop the others. The Operator changes plan's email and both plan and rev lose
    # their tokens, so each needs a new one minted: rev gets it, plan is no longer ours to touch.
    ferro.succeed(email("plan", "plan@example.com"))
    # rev also holds a second token, made behind Ferromancer's back; its re-mint must revoke that and the old stored one.
    old_rev = ferro.succeed(tok.format("rev")).strip()
    extra = json.loads(ferro.succeed(op + "/users/rev/tokens -d '{\"name\":\"extra\",\"scopes\":[\"read:user\"]}'"))["sha1"]
    as_token = lambda t: f"curl -s -o /dev/null -w '%{{http_code}}' -H 'Authorization: token {t}' {gitea}/user"
    for t in [old_rev, extra]:
        ferro.succeed(as_token(t) + " | grep -qx 200")
    ferro.succeed(f"{psql} \"delete from agent_tokens where agent in ('plan', 'rev')\"")
    ferro.systemctl("restart ferromancer")  # provisions every Agent again, in name order: plan fails before rev
    ferro.wait_until_succeeds(health("plan") + " | grep -q '^false:.'")
    ferro.wait_until_succeeds(tok.format("rev") + " | grep -q .")  # provisioned after plan failed
    assert ferro.succeed(tok.format("plan")).strip() == ""
    assert ferro.succeed(tok.format("rev")).strip() != tokens_before.split()[3]
    for n in ["dev", "boss", "rev"]:
        ferro.succeed(health(n) + " | grep -qx 'true:none'")
    for t in [old_rev, extra]:
        ferro.succeed(as_token(t) + " | grep -qx 401")
    ferro.succeed(as_token(ferro.succeed(tok.format("rev")).strip()) + " | grep -qx 200")
    assert len(json.loads(ferro.succeed(op + "/users/rev/tokens"))) == 1
    # Cured without another restart: still retried, and healthy again with a working token.
    ferro.succeed(email("plan", "plan@bots.invalid"))
    ferro.wait_until_succeeds(health("plan") + " | grep -qx 'true:none'")
    ferro.succeed(bot("plan", "/user", "") + " | grep -q 200")

    # A name taken by an account Ferromancer did not create is not adopted: squat's account becomes an ordinary user
    # (own email and password, own token), and provisioning marks the Agent unhealthy and leaves the account alone,
    # which includes not turning it back into a Bot.
    ferro.wait_until_succeeds(health("squat") + " | grep -qx 'true:none'")
    ferro.succeed(op + "/admin/users/squat -X PATCH -d '{\"type\":\"User\"}'")
    ferro.succeed(op + "/admin/users/squat -X PATCH -d '{\"login_name\":\"squat\",\"source_id\":0,\"email\":\"squat@example.com\",\"password\":\"hunter2hunter2\",\"must_change_password\":false}'")
    mine = json.loads(ferro.succeed("curl -sf -u squat:hunter2hunter2 -H 'Content-Type: application/json' " + gitea + "/users/squat/tokens -d '{\"name\":\"mine\",\"scopes\":[\"read:user\"]}'"))["sha1"]
    ferro.succeed(f"{psql} \"delete from agent_tokens where agent = 'squat'\"")
    ferro.systemctl("restart ferromancer")
    ferro.wait_until_succeeds(health("squat") + " | grep -qx 'false:username taken by a non-Agent account'")
    ferro.sleep(5)  # two sweeps of retries go by and leave it be
    assert ferro.succeed(tok.format("squat")).strip() == ""
    ferro.succeed("curl -sf -u squat:hunter2hunter2 " + gitea + "/user | grep -q '\"email\":\"squat@example.com\"'")  # password and email kept
    ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/users/squat | grep -q '\"type\":\"User\"'")  # and not converted
    ferro.succeed(as_token(mine) + " | grep -qx 200")  # token kept
    for n in ["dev", "boss", "rev", "plan"]:
        ferro.succeed(health(n) + " | grep -qx 'true:none'")
    # An Agent whose provider's key file is missing, or whose model its provider does not have, is unhealthy with the reason
    # (the other Agents and the backend are fine), and gets no Run for an issue assigned to it.
    ferro.wait_until_succeeds(health("nokey") + " | grep -qx 'false:the API key file of provider gone is missing or empty'")
    ferro.wait_until_succeeds(health("badmodel") + " | grep -qx 'false:model nope is unknown to provider anthropic'")
    ferro.succeed("systemctl is-active ferromancer")
    ferro.succeed(bot("boss", "/repos/ferro/r1/issues", '{"title":"for the unhealthy"}') + " | grep -q 201")
    for n in ["nokey", "badmodel"]:
        ferro.succeed(bot("boss", "/repos/ferro/r1/issues/4", f'{{"assignees":["{n}"]}}') + " -X PATCH | grep -q 201")
        ferro.sleep(6)  # three sweeps go by: no Run is to start
        assert ferro.succeed(f"{psql} \"select count(*) from runs where agent = '{n}'\"").strip() == "0"
    ferro.succeed(bot("boss", "/repos/ferro/r1/issues/4", '{"state":"closed"}') + " -X PATCH | grep -q 201")

    # Secrets: the service reads its credentials (the Operator's password; provider keys go to Runs alone, so a missing
    # one does not stop it); a pool user can read neither the files nor the service's copies.
    ferro.succeed("sudo -u ferromancer grep -q hunter2hunter2 /run/credentials/ferromancer.service/operator-password")
    ferro.fail("ls /run/credentials/ferromancer.service/ | grep -q provider")
    ferro.fail("sudo -u ferromancer cat /run/host-secrets/anthropic")
    ferro.fail("sudo -u pool1 cat /run/host-secrets/op /run/host-secrets/anthropic")
    ferro.fail("sudo -u pool1 cat /run/credentials/ferromancer.service/operator-password")
    ferro.fail("sudo -u gitea cat /run/host-secrets/anthropic")

    # Bootstrap made the Operator an admin who can log in, plus the org; only admins may make more.
    ferro.wait_for_unit("ferromancer-bootstrap.service")
    ferro.succeed("curl -sf -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/user | grep -q '\"is_admin\":true'")
    org = "curl -sf -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/orgs/ferro"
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

    # Runs: the backend starts the fake Pi as a transient unit under a pool user, in a home that is empty at start
    # and wiped at the end; the Run row records the lifecycle and the events land in a session file.
    sock = "--unix-socket /run/ferromancer/ctl.sock -H 'Content-Type: application/json' http://x/runs"
    start = lambda agent: f"sudo -u ferromancer curl -sf {sock} -d '{{\"agent\":\"{agent}\",\"prompt\":\"go\"}}'"
    ferro.succeed("test $(" + start("ghost").replace("curl -sf", "curl -s -o /dev/null -w '%{http_code}'") + ") = 404")
    ferro.fail(f"sudo -u pool1 curl -sf {sock} -d '{{}}'")  # a Workspace cannot reach the socket
    ferro.succeed("touch /home/pool1/stale /home/pool2/stale")  # left over: must be gone when the Run starts
    ferro.succeed(f"({start('dev')} & {start('rev')} & wait)")
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='running'\") = 2")
    ferro.wait_until_succeeds("pgrep -u pool1 fake-pi && pgrep -u pool2 fake-pi")  # two Runs, two users, same time (the row says running once the prompt is queued, slightly before the unit is up)
    # Only a Chat Run's Pi is started with the ask_operator extension (`-e`, below): these are Task Runs, which have no such tool.
    argv = lambda user: ferro.succeed(f"tr '\\0' ' ' < /proc/$(pgrep -u {user} fake-pi)/cmdline")
    assert all(argv(u).strip().endswith("fake-pi") and " -e " not in argv(u) and "ask-operator" not in argv(u) for u in ["pool1", "pool2"]), argv("pool1")
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='succeeded'\") = 2")
    users = set()
    for row in ferro.succeed(f"{psql} 'select id, workspace_user, exit_reason, ended_at >= started_at, agent from runs order by id'").splitlines():
        rid, user, reason, ordered, agent = row.split("|")
        assert (reason, ordered) == ("settled", "t"), row
        events = [json.loads(l) for l in ferro.succeed(f"cat /state/ferromancer/runs/{rid}.jsonl").splitlines()]
        out = [e["result"]["content"][0]["text"] for e in events if e["type"] == "tool_execution_end"]
        assert out[0].strip() == "root", out  # uid 0 in its own user namespace, which is the pool user outside (pgrep -u below)
        assert out[1].strip() == "0", out  # home empty at start
        assert "Permission denied" in out[3], out  # the other Run's home is unreadable
        assert out[4].strip() == f"/run/{user}", out
        assert events[-1]["type"] == "agent_settled"
        assert out[6].splitlines() == [f"own={user}", "internet=hello-internet", "gitea=200"], out  # same port in both Runs, outbound, Gitea on its own loopback
        assert out[9].strip() == "tmp=1 vartmp=1 shm=1 ipc=1", out  # only its own leftovers, none of the other Run's or an earlier one's
        # Each Run was pointed at its own Agent's bundle, a writable copy of it, with telemetry and update checks off.
        head, writable, settings, *prompt = out[10].splitlines()
        assert head == f"dir=/run/{user}/pi-agent telemetry=0 offline=1 skip=1" and writable == "writable", out[10]
        settings = json.loads(settings)
        keys = {"dev": ("anthropic", "sk-test"), "rev": ("other", "sk-other")}
        assert (settings["defaultProvider"], settings["defaultModel"], settings["enableInstallTelemetry"]) == (keys[agent][0], "m", False), settings
        assert out[11].strip() == f"key={keys[agent][1]}", out[11]  # its own Agent's provider key, as Pi's models.json names it
        assert out[12].splitlines() == (["ferro-placeholder", "hi", "---", "name: hi", "description: Say hi.", "---", "Hi."] if agent == "dev" else []), out[12]  # the Agent's own skills, none for the other
        role = {"dev": "implementer", "rev": "reviewer"}[agent]
        assert "\n".join(prompt) == "\n\n".join([prompts["base"].strip(), prompts[role].strip(), agent.upper() + "-PROMPT"]), prompt  # base, then Role, then the Agent's own
        assert (settings.get("defaultThinkingLevel"), settings.get("defaultTools")) == (("high", ["-bash"]) if agent == "dev" else (None, None)), settings
        users.add(user)
    assert users == {"pool1", "pool2"}, users
    for u in ["pool1", "pool2"]:
        ferro.succeed(f"test -z \"$(ls -A /home/{u})\" && test ! -e /run/{u}")  # wiped at the end
    # A Pi that dies mid-Run fails the Run and still releases and wipes its Workspace.
    ferro.succeed(start("dev"))
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='running'\") = 1")
    ferro.wait_until_succeeds("pkill -KILL fake-pi")
    ferro.wait_until_succeeds(f"{psql} \"select state || ': ' || exit_reason from runs where id = 3\" | grep -qx 'failed: pi exited before settling'")
    for u in ["pool1", "pool2"]:
        ferro.succeed(f"test -z \"$(ls -A /home/{u})\" && test ! -e /run/{u}")
    ferro.wait_until_fails("pgrep passt")  # pasta went with the unit
    # Stopping the unit takes pasta with it too.
    ferro.succeed("touch /run/hold")  # keeps the Run alive
    ferro.succeed(start("dev"))
    ferro.wait_until_succeeds("pgrep passt && pgrep fake-pi")
    ferro.succeed("systemctl stop $(systemctl list-units --plain --no-legend 'ferro-run-*' | cut -d' ' -f1)")
    ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = 4\" | grep -qx failed")
    ferro.succeed("rm /run/hold")
    ferro.wait_until_fails("pgrep passt")

    # The sweep starts a Task Run for an issue assigned to an Agent, once nothing open blocks it. Blocked by an open
    # issue it waits; the closed blocker is still in Gitea's dependency list and must not matter.
    boss = lambda path, data, method="POST": bot("boss", path, data) + f" -X {method}"
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r2","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/r2/issues", '{"title":"blocker"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/r2/issues", '{"title":"build it"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/r2/issues/2/dependencies", '{"owner":"ferro","repo":"r2","index":1}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/r2/issues/2", '{"assignees":["dev"]}', "PATCH") + " | grep -q 201")
    ferro.sleep(7)  # three sweeps go by: no Run is to start while blocked
    task = "select count(*) from runs where repo = 'ferro/r2' and issue = 2"
    assert ferro.succeed(f"{psql} \"{task}\"").strip() == "0"
    ferro.succeed(boss("/repos/ferro/r2/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")
    ferro.wait_until_succeeds(f"test $({psql} \"{task} and state = 'running'\") = 1")
    assert ferro.succeed(f"{psql} 'select repo || issue from claims'").strip() == "ferro/r22"  # held while it runs
    ferro.wait_until_succeeds(f"test $({psql} \"{task} and state = 'succeeded'\") = 1")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")  # released
    ferro.sleep(5)  # two sweeps go by: the issue is closed, and a second Run would have started during the first
    assert ferro.succeed(f"{psql} \"{task}\"").strip() == "1"
    rid, user = ferro.succeed(f"{psql} \"select id, workspace_user from runs where repo = 'ferro/r2'\"").strip().split("|")
    session = ferro.succeed(f"cat /state/ferromancer/runs/{rid}.jsonl")
    out = [e["result"]["content"][0]["text"] for e in map(json.loads, session.splitlines()) if e["type"] == "tool_execution_end"]
    assert "remote=http://127.0.0.1:3000/ferro/r2.git" in out[5].splitlines(), out  # cloned, and no token in the URL
    assert "branch=main" in out[5].splitlines(), out
    ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r2/branches/fake-work")  # pushed as the Agent
    assert ferro.succeed(f"{psql} \"select token from agent_tokens where agent = 'dev'\"").strip() not in session
    comments = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r2/issues/2/comments"))
    by_dev = [c["body"] for c in comments if c["user"]["login"] == "dev"]
    assert f"Run started: [run {rid}]({ui}/runs/{rid})" in by_dev[0], by_dev  # absolute: Gitea would resolve a relative link inside the repo page
    assert "fake pi was here" in by_dev, by_dev
    ferro.succeed(f"test -z \"$(ls -A /home/{user})\"")

    # With every Workspace busy the loop still protects and provisions, and the sweep takes no Claim for an item it
    # cannot start. Two held Runs fill the pool; r3's issue is Runnable (and would stall the sweep), then a repo
    # created afterwards is protected and stripped of its creator's admin within a few sweeps.
    ferro.succeed("touch /run/hold")
    ferro.succeed(f"({start('dev')} & {start('rev')} & wait)")
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='running'\") = 2")
    # Each held Run is in a namespace of its own, which only its own listeners, outbound traffic and the Gitea forward cross.
    # Probe from inside each one (nsenter into the fake Pi's namespaces). curl exits 0 on any HTTP answer, 7 on a refusal.
    in_ns = lambda u, cmd: f"nsenter -t $(pgrep -u {u} fake-pi) -U -n --preserve-credentials -- {cmd}"
    probe = lambda u, host, port: in_ns(u, f"curl -s -m 3 -o /dev/null http://{host}:{port}/")
    for u in ["pool1", "pool2"]:
        ferro.wait_until_succeeds(in_ns(u, f"curl -sf -m 3 http://127.0.0.1:400{u[-1]}/who"))  # bound its two ports
    addrs = ferro.succeed("ip -4 -o addr show | awk '{print $4}' | cut -d/ -f1").split()  # 127.0.0.1 and every guest address
    gw = ferro.succeed(in_ns("pool1", "ip -4 route show default")).split()[2]
    # Everything a Run can reach, by loopback, the gateway or any guest address, across the guest's own services (nginx,
    # the backend, Postgres, Gitea) and every Run's ports. Only its own listeners, and Gitea on the loopback forward, answer.
    for u in ["pool1", "pool2"]:
        own = ferro.succeed(in_ns(u, "ip -4 -o addr show scope global")).split()[3].split("/")[0]  # pasta copies a guest address in
        reached = {(h, p) for h in ["127.0.0.1", gw, fakehost_ip, outside_ip] + addrs for p in [80, 8000, 8080, 5432, 3000, 4000, 4001, 4002]
                   if ferro.execute(probe(u, h, p))[0] == 0}
        mine = 4000 + int(u[-1])
        # Only the outside node's 8000 answers beyond the Run's own ports: the guest's other addresses (where pasta would
        # connect from the host side) and the stand-in for the hypervisor's host (fakehost) are dropped by uid.
        assert reached == {("127.0.0.1", 3000), ("127.0.0.1", 4000), ("127.0.0.1", mine), (own, 4000), (own, mine), (outside_ip, 8000)}, (u, reached)
    for port in [80, 8080, 3000]:
        ferro.succeed(f"curl -s -m 3 -o /dev/null http://127.0.0.1:{port}/")  # control: the same services answer outside the Runs
    ferro.succeed(f"curl -sf -m 3 http://{fakehost_ip}:8000/ | grep -q hello-host")  # control: the guest itself reaches fakehost
    # Nothing a Run binds is reachable from the guest or from another machine.
    for host in addrs:
        for port in [4000, 4001, 4002]:
            ferro.fail(f"curl -s -m 3 -o /dev/null http://{host}:{port}/")
            if host != "127.0.0.1":
                outside.fail(f"curl -s -m 3 -o /dev/null http://{host}:{port}/")
    # Each Run left files and a message queue behind that the guest does not see.
    ferro.succeed("test -z \"$(ls /tmp/m* /var/tmp/m* /dev/shm/m* 2>/dev/null)\"")
    ferro.succeed("test $(ipcs -q | grep -c '^0x') = 0")
    ferro.succeed("test $(pgrep -c passt) = 2")  # one per Run (pasta is passt under another name; its process is passt.avx2 or passt)
    # Each held Run's unit holds its own Agent's provider key as a credential and exports it to Pi, and nobody else sees it:
    # not the other Run's user, the backend, argv, the unit's properties (Environment), another process's environment
    # or any file but the credentials. Every "cannot" below says why (EACCES, not a typo), and each search has a control
    # that it finds the real thing, so an empty answer cannot mean a search that looks nowhere.
    # The patterns are written `[s]k-...` so that grep's own command line does not match.
    holders, creds = {}, []
    for u, other in [("pool1", "pool2"), ("pool2", "pool1")]:
        hrun, who = sql(f"select id || ' ' || agent from runs where workspace_user = '{u}' and state = 'running'").split()
        hkey = {"dev": "sk-test", "rev": "sk-other"}[who]
        hunit, hcred = f"ferro-run-{hrun}.service", f"/run/credentials/ferro-run-{hrun}.service/provider-key"
        pid = ferro.succeed(f"pgrep -u {u} fake-pi").strip()
        holders[hkey], creds = (pid, u), creds + [hcred]
        assert ferro.succeed(f"sudo -u {u} cat {hcred}").strip() == hkey
        assert ferro.succeed(f"grep -az ^FERRO_API_KEY= /proc/{pid}/environ | tr -d '\\0'").strip() == f"FERRO_API_KEY={hkey}"  # Pi's environment
        for reader in [other, "ferromancer", "gitea"]:
            for path in [hcred, f"/proc/{pid}/environ"]:
                status, out = ferro.execute(f"sudo -u {reader} cat {path} 2>&1")
                assert status != 0 and "Permission denied" in out and hkey not in out, (reader, path, out)
        show = ferro.succeed(f"systemctl show {hunit}")
        props = dict(l.split("=", 1) for l in show.splitlines() if "=" in l)
        assert (props["Id"], props["ActiveState"]) == (hunit, "active"), props  # control: the running unit's own properties
        assert "FERRO_API_KEY" not in props["Environment"] and "sk-test" not in show and "sk-other" not in show, props["Environment"]
    # In no process's argv (grep exits 1 on no match and 2 on a process that has gone, hence the `|| true`) ...
    assert ferro.succeed("grep -l -a '[f]ake-pi' /proc/[0-9]*/cmdline || true") != ""  # control: argv is searched
    assert ferro.succeed("grep -l -a -e '[s]k-test' -e '[s]k-other' /proc/[0-9]*/cmdline || true") == ""
    # ... in the environment of its own Run's Pi and the processes under it (they inherit it), and of no process of
    # any other user (a process that has gone before stat reads it is no longer a leak) ...
    for hkey, (pid, u) in holders.items():
        rows = ferro.succeed(f"for f in $(grep -l -a 'FERRO_API_KEY=[{hkey[0]}]{hkey[1:]}' /proc/[0-9]*/environ); do echo $f $(stat -c %U $(dirname $f)); done || true")
        rows = [l.split() for l in rows.splitlines()]
        assert f"/proc/{pid}/environ" in [r[0] for r in rows] and {r[1] for r in rows if len(r) == 2} == {u}, (hkey, rows)
    # ... and in no file but the two credentials (the Runs' transcripts are the record of what the fake Pi echoed, the
    # share is where the keys come from).
    files = ferro.succeed("grep -rla -e '[s]k-test' -e '[s]k-other' --exclude-dir=host-secrets --exclude-dir=runs /run /tmp /var /home /state /root /etc || true").split()
    assert sorted(files) == sorted(creds), files
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r3","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/r3/issues", '{"title":"waits"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/r3/issues/1", '{"assignees":["dev"]}', "PATCH") + " | grep -q 201")
    ferro.sleep(5)  # two sweeps go by: r3's issue is Runnable but no Run is to start
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r4","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(op + "/repos/ferro/r4/collaborators/boss -X PUT -d '{\"permission\":\"admin\"}'")
    ferro.wait_until_succeeds(op + "/repos/ferro/r4/branch_protections/main | grep -q '\"required_approvals\":1'")
    ferro.wait_until_succeeds(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/repos/ferro/r4/collaborators/boss) = 404")
    ferro.succeed("pgrep -u pool1 fake-pi && pgrep -u pool2 fake-pi")  # the pool was full throughout
    assert ferro.succeed(f"{psql} 'select count(*) from claims'").strip() == "0"  # no Run, no Claim
    assert ferro.succeed(f"{psql} \"select count(*) from runs where repo = 'ferro/r3'\"").strip() == "0"
    # Once a Workspace is free a later sweep starts it.
    ferro.succeed("rm /run/hold")
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/r3'\") -ge 1")
    ferro.succeed(boss("/repos/ferro/r3/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or it would start again
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")

    # The review trigger: an implementer opens a pull request that closes an issue and requests the reviewer. The reviewer's
    # Run starts on the pull request, in a Workspace checked out at its head, comments there, approves and merges.
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r5","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/r5/issues", '{"title":"ship it"}', "POST") + " | grep -q 201")
    # The pull request's branch is named to hurt: a leading `-` (an option to git fetch, here one that runs a command, which would leave `pwned`),
    # and `%` and `$` (which systemd expands in a command line). Only the pull request's number may reach the seed.
    br = "--upload-pack=touch''${IFS}pwned-%h-%H-''${HOME}-$$"
    ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/r5.git r5 && cd r5 && git checkout -q -b feat && echo from-the-pr > pr.txt && git add pr.txt && {git} commit -qm feat && git push -q origin 'HEAD:refs/heads/{br}'")
    head = ferro.succeed("git -C /tmp/r5 rev-parse HEAD").strip()
    ferro.succeed(bot("dev", "/repos/ferro/r5/pulls", json.dumps({"head": br, "base": "main", "title": "ship", "body": "Closes #1"})) + " | grep -q 201")  # number 2
    ferro.sleep(5)  # two sweeps go by: no reviewer is requested yet, so no Run is to start
    review_runs = "select count(*) from runs where repo = 'ferro/r5' and issue = 2 and trigger = 'review'"
    assert ferro.succeed(f"{psql} \"{review_runs}\"").strip() == "0"
    ferro.succeed(bot("dev", "/repos/ferro/r5/pulls/2/requested_reviewers", '{"reviewers":["rev"]}') + " | grep -q 201")
    ferro.wait_until_succeeds(f"test $({psql} \"{review_runs} and agent = 'rev' and state = 'succeeded'\") = 1")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
    pull = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r5/pulls/2"))
    assert pull["merged"] is True and pull["state"] == "closed", pull
    ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r5/issues/1 | grep -q '\"state\":\"closed\"'")  # closed by the merge
    rid5 = ferro.succeed(f"{psql} \"select id from runs where repo = 'ferro/r5'\"").strip()
    session5 = ferro.succeed(f"cat /state/ferromancer/runs/{rid5}.jsonl")
    assert "started by the review trigger on pull request ferro/r5#2: ship" in session5 and "/ferro/r5/pulls/2" in session5, session5  # the item, the trigger and the link
    out = [e["result"]["content"][0]["text"] for e in map(json.loads, session5.splitlines()) if e["type"] == "tool_execution_end"]
    assert out[5].splitlines()[1:] == ["branch=HEAD", f"head={head}", "file=from-the-pr", "pwned=no", "merge=200"], out[5]  # the Workspace was at the head
    comments = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r5/issues/2/comments"))
    assert any(c["user"]["login"] == "rev" and f"Run started: [run {rid5}]({ui}/runs/{rid5}) (review for ship)" in c["body"] for c in comments), comments  # on the pull request
    ferro.sleep(5)  # two sweeps go by: the pull request is closed, and a second Run would have started during the first
    assert ferro.succeed(f"{psql} \"select count(*) from runs where repo = 'ferro/r5'\"").strip() == "1"

    # Reviewers run in series, in request order: rev2 is asked first and approves without merging, then rev's Run starts,
    # approves and merges (the approval that completes the requirement). Each prompt says which it is.
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r6","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/r6/issues", '{"title":"in series"}', "POST") + " | grep -q 201")
    ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/r6.git r6 && cd r6 && git checkout -q -b feat && echo from-the-pr > pr.txt && git add pr.txt && {git} commit -qm feat && git push -q origin feat")
    ferro.succeed(bot("dev", "/repos/ferro/r6/pulls", json.dumps({"head": "feat", "base": "main", "title": "serial", "body": "Closes #1"})) + " | grep -q 201")  # number 2
    ferro.succeed(bot("dev", "/repos/ferro/r6/pulls/2/requested_reviewers", '{"reviewers":["rev2","rev"]}') + " | grep -q 201")
    series = "select agent from runs where repo = 'ferro/r6' and issue = 2 and state = 'succeeded' order by started_at"
    ferro.wait_until_succeeds(f"test \"$({psql} \"{series}\" | tr '\\n' ' ')\" = 'rev2 rev '")
    ferro.succeed(f"{psql} \"select count(*) from runs a, runs b where a.repo = 'ferro/r6' and a.agent = 'rev2' and b.repo = 'ferro/r6' and b.agent = 'rev' and b.started_at >= a.ended_at\" | grep -qx 1")  # rev started after rev2 was done
    pull = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r6/pulls/2"))
    assert pull["merged"] is True and pull["state"] == "closed", pull
    for who, merge, prompt in [("rev2", "merge=405 There are official review requests", "1 more reviewer(s) follow you: approve if it is good, but do not merge"), ("rev", "merge=200", "Your approval completes the review: once you approve, merge")]:
        rid6 = ferro.succeed(f"{psql} \"select id from runs where repo = 'ferro/r6' and agent = '{who}'\"").strip()
        session6 = ferro.succeed(f"cat /state/ferromancer/runs/{rid6}.jsonl")
        assert prompt in session6, session6
        out = [e["result"]["content"][0]["text"] for e in map(json.loads, session6.splitlines()) if e["type"] == "tool_execution_end"]
        assert out[5].splitlines()[-1] == merge, out[5]

    # The Rework trigger: the reviewer requests changes on a pull request assigned to its implementer. The reviewer is no longer pending, so only the
    # implementer's Rework Run starts (seeded at the head, told the branch), pushes the fix to the branch and asks the reviewer again; then the
    # review Run approves and merges. Each review is newer than the Run before it, so nothing starts twice.
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"rw","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/rw/issues", '{"title":"unassigned, so the pull request is number 2"}', "POST") + " | grep -q 201")
    ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/rw.git rw && cd rw && git checkout -q -b feat && echo from-the-pr > pr.txt && git add pr.txt && {git} commit -qm feat && git push -q origin feat")
    headw = ferro.succeed("git -C /tmp/rw rev-parse HEAD").strip()
    ferro.succeed(bot("dev", "/repos/ferro/rw/pulls", json.dumps({"head": "feat", "base": "main", "title": "rework me", "assignees": ["dev"]})) + " | grep -q 201")  # number 2
    ferro.succeed(bot("dev", "/repos/ferro/rw/pulls/2/requested_reviewers", '{"reviewers":["rev"]}') + " | grep -q 201")
    runsw = "select agent || ':' || trigger from runs where repo = 'ferro/rw' and issue = 2 and state = 'succeeded' order by started_at"
    ferro.wait_until_succeeds(f"test \"$({psql} \"{runsw}\" | tr '\\n' ' ')\" = 'rev:review dev:rework rev:review '")
    pull = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/rw/pulls/2"))
    assert pull["merged"] is True and pull["state"] == "closed", pull
    ferro.sleep(5)  # two sweeps go by: the pull request is closed, so nothing else starts
    assert ferro.succeed(f"{psql} \"select count(*) from runs where repo = 'ferro/rw'\"").strip() == "3"
    ridw = ferro.succeed(f"{psql} \"select id from runs where repo = 'ferro/rw' and trigger = 'rework'\"").strip()
    sessionw = ferro.succeed(f"cat /state/ferromancer/runs/{ridw}.jsonl")
    assert "started by the rework trigger on pull request ferro/rw#2: rework me" in sessionw and "git push origin HEAD:'feat'" in sessionw, sessionw
    out = [e["result"]["content"][0]["text"] for e in map(json.loads, sessionw.splitlines()) if e["type"] == "tool_execution_end"]
    assert out[5].splitlines()[1] == "branch=HEAD" and "reworked" in out[5].splitlines(), out[5]  # detached at the pull request's head, not on a branch of its own
    assert ferro.succeed("git -C /tmp/rw ls-remote origin refs/pull/2/head").split()[0] != headw  # the fix is in the pull request

    # An issue with an open pull request that closes it (here a draft) is parked: assigned, and even commented on, it gets no
    # Run. Once the pull request is closed without merging the issue is Runnable again.
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"park","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/park/issues", '{"title":"parked"}', "POST") + " | grep -q 201")
    ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/park.git park && cd park && git checkout -q -b feat && echo from-the-pr > pr.txt && git add pr.txt && {git} commit -qm feat && git push -q origin feat")
    ferro.succeed(bot("dev", "/repos/ferro/park/pulls", json.dumps({"head": "feat", "base": "main", "title": "WIP: park", "body": "Closes #1"})) + " | grep -q 201")  # number 2
    assert json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/park/pulls/2"))["draft"] is True
    ferro.succeed(boss("/repos/ferro/park/issues/1", '{"assignees":["dev"]}', "PATCH") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/park/issues/1/comments", '{"body":"any news?"}', "POST") + " | grep -q 201")
    ferro.sleep(7)  # three sweeps go by: the issue is parked, so no Run is to start
    parked = "select count(*) from runs where repo = 'ferro/park'"
    assert ferro.succeed(f"{psql} \"{parked}\"").strip() == "0"
    ferro.succeed(boss("/repos/ferro/park/pulls/2", '{"state":"closed"}', "PATCH") + " | grep -q 201")
    ferro.wait_until_succeeds(f"test $({psql} \"{parked} and issue = 1 and trigger = 'issue'\") = 1")
    ferro.succeed(boss("/repos/ferro/park/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or it would start again
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")

    # One repo that cannot be read never stops the sweep. With issues and pull requests both disabled Gitea answers 404 to `bad`'s issue
    # listing (the route needs either unit), every time. Its assigned issue is unreachable, so the sweep skips the whole repo, logs it,
    # and still starts a Run in `ok` and protects `late`, created after it. A repo with only pull requests disabled (`nopr`) is no
    # such failure: its pull request listing 404s too, but it has none, so its issue gets its Run and nothing is logged for it.
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"bad","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/bad/issues", '{"title":"unreadable","assignees":["dev"]}', "POST") + " | grep -q 201")
    ferro.succeed(op + "/repos/ferro/bad -X PATCH -d '{\"has_issues\":false,\"has_pull_requests\":false}'")
    ferro.succeed(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/repos/ferro/bad/issues) = 404")
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"nopr","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(op + "/repos/ferro/nopr -X PATCH -d '{\"has_pull_requests\":false}'")
    ferro.succeed(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/repos/ferro/nopr/pulls) = 404")
    ferro.succeed(boss("/repos/ferro/nopr/issues", '{"title":"no pulls here","assignees":["dev"]}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"ok","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/repos/ferro/ok/issues", '{"title":"readable","assignees":["dev"]}', "POST") + " | grep -q 201")
    ferro.succeed(boss("/orgs/ferro/repos", '{"name":"late","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/ok'\") = 1")
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/nopr' and issue = 1 and trigger = 'issue'\") = 1")
    ferro.wait_until_succeeds(op + "/repos/ferro/late/branch_protections/main | grep -q '\"required_approvals\":1'")
    ferro.succeed("journalctl -u ferromancer --no-pager | grep -q 'reading ferro/bad failed, skipping it this sweep: .*/repos/ferro/bad/issues'")
    ferro.fail("journalctl -u ferromancer --no-pager | grep -q 'reading ferro/nopr failed'")
    ferro.succeed(boss("/repos/ferro/ok/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or it would start again
    ferro.succeed(boss("/repos/ferro/nopr/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
    assert ferro.succeed(f"{psql} \"select count(*) from runs where repo = 'ferro/bad'\"").strip() == "0"
    ferro.succeed(op + "/repos/ferro/bad -X DELETE")
    ferro.succeed(op + "/repos/ferro/nopr -X DELETE")

    # The Run list: the Operator's API, filtered and paged by the database. Every answer is compared with the table itself.
    assert sign_in("/tmp/op2", "op", "hunter2hunter2") == f"303 {ui}/"
    api_runs = lambda q="": json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 '{ui}/api/runs{q}'"))
    table_ids = lambda where="": [int(i) for i in ferro.succeed(f"{psql} \"select id from runs {where} order by id desc\"").split()]
    assert code("/tmp/anon", ui + "/api/runs?agent=dev").startswith("401")
    assert table_ids() and len(table_ids("where state = 'failed'")) >= 2 and len(table_ids("where trigger = 'issue'")) >= 2
    for q, where in [
        ("", ""),
        ("?agent=dev", "where agent = 'dev'"),
        ("?agent=rev", "where agent = 'rev'"),
        ("?state=failed", "where state = 'failed'"),
        ("?state=succeeded", "where state = 'succeeded'"),
        ("?repo=ferro/r2", "where repo = 'ferro/r2'"),
        ("?trigger=issue", "where trigger = 'issue'"),
        ("?agent=dev&state=succeeded&repo=ferro/r3", "where agent = 'dev' and state = 'succeeded' and repo = 'ferro/r3'"),
        ("?agent=nobody", "where false"),
    ]:
        page = api_runs(q)
        assert [r["id"] for r in page["runs"]] == table_ids(where) and page["next"] is None, (q, page)
    [r2] = api_runs("?repo=ferro/r2")["runs"]
    assert (r2["id"], r2["agent"], r2["state"], r2["trigger"], r2["issue"], r2["exit_reason"]) == (int(rid), "dev", "succeeded", "issue", 2, "settled"), r2
    assert r2["started_at"].endswith("Z") and r2["ended_at"].endswith("Z") and r2["started_at"] <= r2["ended_at"], r2
    manual = api_runs("?state=failed")["runs"][-1]  # the first Run the test started by hand and killed
    assert (manual["id"], manual["trigger"], manual["repo"], manual["issue"]) == (3, None, None, None), manual
    # Keyset pages: each starts where the last ended, and together they are the whole list.
    seen, before = [], ""
    while True:
        page = api_runs(f"?limit=3{before}")
        assert 0 < len(page["runs"]) <= 3
        seen += [r["id"] for r in page["runs"]]
        if page["next"] is None:
            break
        assert page["next"] == seen[-1]
        before = f"&before={page['next']}"
    assert seen == table_ids(), seen
    assert len(api_runs("?limit=0")["runs"]) == 1 and len(api_runs("?limit=100000")["runs"]) == len(seen)  # clamped, not an error
    ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' '{ui}/api/runs?before=x') = 400")
    # Thousands of Runs: a filtered page, a rare filter and a deep page each answer well within a second.
    ferro.succeed(f"""{psql} "insert into runs (agent, workspace_user, state, repo, issue, trigger, started_at, ended_at)
        select 'bulk' || (i % 5), 'pool1', (array['succeeded', 'failed'])[1 + i % 2], 'ferro/bulk' || (i % 10), i, 'issue',
               now() - i * interval '1 minute', now() - i * interval '1 minute' + interval '30 seconds'
        from generate_series(1, 20000) i" """)
    timed = lambda q: float(ferro.succeed(f"curl -sf -b /tmp/op2 -o /tmp/page.json -w '%{{time_total}}' '{ui}/api/runs{q}'"))
    for q in ["?agent=bulk3&state=failed", "?repo=ferro/bulk7&limit=200", "?agent=bulk4&state=succeeded&repo=ferro/bulk4", "?before=100&limit=200", ""]:
        assert timed(q) < 1, q
    assert len(api_runs("?agent=bulk3&state=failed")["runs"]) == 50
    assert all(r["agent"] == "bulk3" and r["state"] == "failed" for r in api_runs("?agent=bulk3&state=failed")["runs"])
    ferro.succeed(f"{psql} \"delete from runs where agent like 'bulk%'\"")

    # Run detail: metadata, the Gitea item, and the transcript parsed from the session file the row records.
    run_json = lambda i: json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 '{ui}/api/runs/{i}'"))
    d = run_json(rid)
    assert (d["id"], d["agent"], d["state"], d["trigger"], d["repo"], d["issue"], d["exit_reason"]) == (int(rid), "dev", "succeeded", "issue", "ferro/r2", 2, "settled"), d
    assert d["item_url"] == f"{ui}/gitea/ferro/r2/issues/2" and d["started_at"] <= d["ended_at"], d
    events = [json.loads(l) for l in session.splitlines()]
    assistant = [e for e in events if e["type"] == "message_end" and e["message"]["role"] == "assistant"]
    assert d["tokens"] == 15 * len(assistant) and abs(d["cost"] - 0.001 * len(assistant)) < 1e-9, d  # the fake Pi's fixed usage, summed
    # The Run row recorded the same at its end, from the usage events.
    row_tokens, row_cost = sql(f"select tokens || ' ' || cost from runs where id = {rid}").split()
    assert int(row_tokens) == d["tokens"] and abs(float(row_cost) - d["cost"]) < 1e-9, (row_tokens, row_cost, d)
    assert d["transcript_expired"] is False
    calls = [t for t in d["transcript"] if t["type"] == "tool_call"]
    assert len(calls) == len([e for e in events if e["type"] == "tool_execution_end"]) and any(t["type"] == "message" and t["role"] == "user" for t in d["transcript"]), d
    assert (calls[0]["name"], calls[0]["is_error"]) == ("bash", False) and "command" in calls[0]["args"] and calls[0]["result"].strip() == "root", calls[0]
    assert [c["result"] for c in calls] == [e["result"]["content"][0]["text"] for e in events if e["type"] == "tool_execution_end"]
    manual = run_json(3)  # killed mid-Run: no usage was reported, the transcript is whatever was written
    assert (manual["trigger"], manual["item_url"], manual["state"]) == (None, None, "failed"), manual
    assert sql("select tokens from runs where id = 3") == str(manual["tokens"])  # a killed Run's row keeps what it had reported
    # An expired transcript (its session file is gone) is a notice, not an error; the metadata stays.
    assert run_json(1)["transcript"] and run_json(1)["tokens"]
    ferro.succeed("rm /state/ferromancer/runs/1.jsonl")
    d = run_json(1)
    assert (d["transcript"], d["transcript_expired"], d["tokens"], d["cost"], d["state"]) == (None, True, None, None, "succeeded"), d  # dev and rev start in parallel: either may be Run 1
    for bad, want in [("abc", "400"), ("1.5", "400"), ("99999999", "404"), ("-1", "404")]:
        ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' '{ui}/api/runs/{bad}') = {want}")
    assert code("/tmp/anon", ui + f"/api/runs/{rid}").startswith("401")

    # Live Run detail: SSE through nginx. A held Run streams while it runs, a reconnect with Last-Event-ID gets only
    # later events, and releasing the hold ends the stream with `end` (the one curl below ends by itself at 120s).
    def sse(text):
        evs = [dict(l.split(": ", 1) for l in b.splitlines() if ": " in l) for b in text.strip().split("\n\n")]
        return [e for e in evs if "event" in e]
    stream = f"curl -sN -b /tmp/op2 '{ui}/api/runs/%s/events'"
    ferro.succeed("touch /run/hold")
    live = int(ferro.succeed(start("dev")))
    ferro.succeed(f"({stream % live} --max-time 120 > /tmp/sse.out 2>&1 &)")
    ferro.wait_until_succeeds("grep -q 'run/hold' /tmp/sse.out")  # the fake Pi has reached the hold
    assert ferro.succeed(f"{psql} \"select state from runs where id = {live}\"").strip() == "running"
    got = sse(ferro.succeed("cat /tmp/sse.out"))
    assert got and all(e["event"] == "item" for e in got), got  # events arrived while running; no end yet
    ids = [int(e["id"]) for e in got]
    assert ids == sorted(set(ids)), ids
    mid = ids[len(ids) // 2]
    again = sse(ferro.succeed(f"{stream % live} --max-time 2 -H 'Last-Event-ID: {mid}' || true"))
    assert [int(e["id"]) for e in again] == [i for i in ids if i > mid] and again, (mid, again)
    ferro.succeed("rm /run/hold")
    ferro.wait_until_succeeds("grep -q '^event: end' /tmp/sse.out")
    got = sse(ferro.succeed("cat /tmp/sse.out"))
    assert got[-1] == {"event": "end", "data": "succeeded"} and all(e["event"] == "item" for e in got[:-1]), got[-1]
    items = []  # what the SPA builds: upsert by index
    for e in got[:-1]:
        d = json.loads(e["data"])
        items[d["index"]:d["index"] + 1] = [d["item"]]
    assert items == run_json(live)["transcript"]  # the same entries as the finished view
    last = got[-2]["id"]
    assert sse(ferro.succeed(f"{stream % live} -H 'Last-Event-ID: {last}'")) == [{"event": "end", "data": "succeeded"}]
    assert code("/tmp/anon", ui + f"/api/runs/{live}/events").startswith("401")
    ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' '{ui}/api/runs/99999999/events') = 404")

    # The daily cost cap: `capped` may spend 0.0005 USD a UTC day and the fake Pi's first message costs 0.001, so its Run
    # (held: it would stay alive) is stopped with the reason and the Agent is paused until the next UTC midnight, which
    # keeps its assigned issue from getting a Run. The pause lifts when its time has passed, with nothing to run for it.
    ferro.succeed("touch /run/hold")
    ferro.succeed(start("capped"))
    ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where agent = 'capped'\" | grep -qx 'failed:cost cap'")
    ferro.succeed(f"{psql} \"select cost >= 0.001 - 1e-9 and tokens >= 15 from runs where agent = 'capped'\" | grep -qx t")  # recorded on the Run
    ferro.wait_until_fails("pgrep fake-pi")  # its unit is gone
    ferro.succeed(f"{psql} \"select paused_until = (date_trunc('day', now() at time zone 'utc') + interval '1 day') at time zone 'utc' from agents_state where agent = 'capped'\" | grep -qx t")
    ferro.succeed(bot("boss", "/repos/ferro/r1/issues", '{"title":"for the capped","assignees":["capped"]}') + " | grep -q 201")
    capped_runs = f"{psql} \"select count(*) from runs where agent = 'capped' and repo = 'ferro/r1'\""
    ferro.sleep(6)  # three sweeps go by: the paused Agent is to get no Run
    assert ferro.succeed(capped_runs).strip() == "0"
    ferro.succeed(f"{psql} \"update agents_state set paused_until = now() - interval '1 second' where agent = 'capped'\"")
    ferro.wait_until_succeeds(f"test $({capped_runs}) -ge 1")  # Runnable again (and capped again at once)
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
    ferro.succeed(f"{psql} \"select paused_until > now() from agents_state where agent = 'capped'\" | grep -qx t")
    n = ferro.succeed(f"{psql} \"select issue from runs where agent = 'capped' and repo = 'ferro/r1' limit 1\"").strip()
    ferro.succeed(bot("boss", f"/repos/ferro/r1/issues/{n}", '{"state":"closed"}') + " -X PATCH | grep -q 201")
    ferro.succeed("rm /run/hold")

    # The Agent page: the Operator's API lists every declared Agent; an unhealthy one carries its reason; the capped one's
    # spend, pause and recent Runs equal what the tables hold (queried here, not through the API).
    get = lambda path: json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 '{ui}/api/agents{path}'"))
    assert sorted(a["name"] for a in get("")) == sorted(["boss", "dev", "rev", "rev2", "plan", "squat", "ghoul", "capped", "nokey", "badmodel"])
    nokey = get("/nokey")
    assert (nokey["healthy"], nokey["reason"], nokey["role"], nokey["reports_to"], nokey["model"]) == (False, "the API key file of provider gone is missing or empty", "implementer", "boss", "gone/m"), nokey
    boss = get("/boss")
    assert (boss["healthy"], boss["reason"], boss["chatable"], boss["reports_to"], boss["description"], boss["paused"], boss["limits"]["daily_cost_cap"]) == (True, None, True, None, "owns", False, 10), boss
    capped = get("/capped")
    today = float(ferro.succeed(f"{psql} \"select coalesce(sum(cost), 0) from runs where agent = 'capped' and started_at >= date_trunc('day', now() at time zone 'utc') at time zone 'utc'\""))
    until = ferro.succeed(f"{psql} \"select to_char(paused_until at time zone 'UTC', 'YYYY-MM-DD HH24:MI:SS') from agents_state where agent = 'capped'\"").strip()
    assert today >= 0.001 and abs(capped["spent_today"] - today) < 1e-9, (capped["spent_today"], today)
    assert capped["paused"] and capped["paused_until"].replace("T", " ").rstrip("Z") == until and capped["limits"] == {"daily_cost_cap": 0.0005}, capped
    assert [r["id"] for r in capped["runs"]] == [int(i) for i in ferro.succeed(f"{psql} \"select id from runs where agent = 'capped' order by id desc limit 10\"").split()] and capped["runs"], capped
    ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' {ui}/api/agents/nobody) = 404")
    assert code("/tmp/anon", ui + "/api/agents").startswith("401") and code("/tmp/anon", ui + "/api/agents/capped").startswith("401")

    # Chat: only a chatable Agent (boss; dev is not) takes a Conversation. Its Chat Run resumes the Conversation's Pi session file,
    # which lives on the state volume and is the pool user's only while the Run lasts. The fake Pi (given `--session`) appends each
    # prompt to it and runs a message starting with "$ " as a shell command, so the Run's output shows the session and the Workspace.
    # A message is answered with the Run's id at once (202); `ask` then waits until Pi has settled that message and reads the reply from the Run's file.
    def chat_post(path, body):
        out = ferro.succeed(f"curl -s -b /tmp/op2 -H 'Origin: {ui}' -H 'Content-Type: application/json' -w '\\n%{{http_code}}' {ui}{path} -d {shlex.quote(json.dumps(body))}")
        text, status = out.rsplit("\n", 1)
        return int(status), (json.loads(text) if text.startswith("{") else text)
    tool_out = lambda run: [e["result"]["content"][0]["text"] for e in map(json.loads, ferro.succeed(f"cat /state/ferromancer/runs/{run}.jsonl").splitlines()) if e["type"] == "tool_execution_end"]
    assert chat_post("/api/conversations", {"agent": "dev"})[0] == 422
    assert chat_post("/api/conversations", {"agent": "nobody"})[0] == 404
    assert chat_post("/api/conversations/1/messages", {"text": "x"})[0] == 404
    ferro.succeed(f"{psql} 'select count(*) from conversations' | grep -qx 0")
    ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' -H 'Content-Type: application/json' {ui}/api/conversations -d '{{\"agent\":\"boss\"}}') = 403")  # no Origin: CSRF
    status, conv = chat_post("/api/conversations", {"agent": "boss"})
    cid = conv["id"]
    assert status == 201 and conv == {"id": cid, "agent": "boss"}, conv
    cdir = f"/state/ferromancer/conversations/{cid}"
    settled = {}
    def ask(c, text):
        status, m = chat_post(f"/api/conversations/{c}/messages", {"text": text})
        if status != 202:
            return status, m
        run = m["run"]
        assert list(m) == ["run"], m
        settled[run] = settled.get(run, 0) + 1
        ferro.wait_until_succeeds(f"test $(grep -c agent_settled /state/ferromancer/runs/{run}.jsonl) -ge {settled[run]}")
        said = [b["text"] for e in map(json.loads, ferro.succeed(f"cat /state/ferromancer/runs/{run}.jsonl").splitlines()) if e["type"] == "message_end" and e["message"]["role"] == "assistant" for b in e["message"]["content"] if b["type"] == "text"]
        return status, {"run": run, "reply": said[-1]}
    status, m1 = ask(cid, "hello")
    run1 = m1["run"]
    assert status == 202 and m1["reply"] == "you said: hello", m1
    ws1 = ferro.succeed(f"{psql} \"select state || ',' || trigger || ',' || conversation || ',' || agent from runs where id = {run1}\"").strip().split(",")
    assert ws1 == ["running", "chat", str(cid), "boss"], ws1
    user1 = ferro.succeed(f"{psql} \"select workspace_user from runs where id = {run1}\"").strip()
    ferro.succeed(f"test $(wc -l < {cdir}/session.jsonl) = 1")
    assert ferro.succeed(f"stat -c %U {cdir} {cdir}/session.jsonl").split() == [user1, user1]  # the Run's user owns it while it lasts
    # A second message goes to the same Run and continues the same session file; the Workspace is at a fixed path.
    status, m2 = ask(cid, "$ echo lines=$(wc -l < /conversation/session.jsonl) cwd=$PWD; touch ~/leftover")
    assert status == 202 and m2["run"] == run1 and m2["reply"] == "done", m2
    assert tool_out(run1)[-1] == "lines=2 cwd=/workspace\n", tool_out(run1)
    # It acts in Gitea as the Agent: a boss (an owner) creates a repo in the org.
    gitea_cmd = r"""h="Authorization: token $(sed 's|^[^:]*://[^:]*:\([^@]*\)@.*|\1|' ~/.git-credentials)"; curl -s -H "$h" http://127.0.0.1:3000/api/v1/user | grep -o '"login":"[a-z]*"'; curl -s -o /dev/null -w "repo=%{http_code}" -H "$h" -H "Content-Type: application/json" http://127.0.0.1:3000/api/v1/orgs/ferro/repos -d '{"name":"chatrepo"}'"""
    assert ask(cid, "$ " + gitea_cmd)[0] == 202
    out = tool_out(run1)[-1]
    assert '"login":"boss"' in out and out.endswith("repo=201"), out
    ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/chatrepo")
    # No other pool user, and not the Run's own user outside its unit, can read the directory.
    other = ({"pool1", "pool2"} - {user1}).pop()
    ferro.fail(f"sudo -u {other} cat {cdir}/session.jsonl")
    ferro.fail(f"sudo -u {user1} cat {cdir}/session.jsonl")
    ferro.fail(f"sudo -u {other} ls /state/ferromancer/conversations")
    # A Run of another Conversation, at the same time, sees only its own directory.
    cid2 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
    status, m = ask(cid2, f"$ echo lines=$(wc -l < /conversation/session.jsonl); cat {cdir}/session.jsonl 2>&1; ls /state/ferromancer 2>&1; ls /conversation")
    out = tool_out(m["run"])[-1]
    assert status == 202 and m["run"] != run1 and "lines=1\n" in out and out.count("Permission denied") == 2 and out.endswith("session.jsonl\n") and "hello" not in out, out
    assert ferro.succeed(f"{psql} \"select workspace_user from runs where id = {m['run']}\"").strip() == other
    # The Run ends (its unit is stopped here, as the idle timeout would): the directory goes back to the backend, and the next
    # message starts a new Run in a fresh Workspace that resumes the same session file.
    ferro.succeed(f"systemctl stop ferro-run-{run1}.service")
    ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {run1}\" | grep -qx failed")
    assert ferro.succeed(f"stat -c %U {cdir} {cdir}/session.jsonl").split() == ["ferromancer"] * 2
    status, m4 = ask(cid, "$ echo lines=$(wc -l < /conversation/session.jsonl) cwd=$PWD $([ -e ~/leftover ] && echo leftover || echo clean)")
    assert status == 202 and m4["run"] != run1, m4
    assert tool_out(m4["run"])[-1] == "lines=4 cwd=/workspace clean\n", tool_out(m4["run"])
    for r in (m4["run"], m["run"]):
        ferro.succeed(f"systemctl stop ferro-run-{r}.service")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
    ferro.wait_until_fails("pgrep fake-pi")
    ferro.succeed(f"{psql} 'select count(*) from runs where conversation is not null' | grep -qx 3")
    ferro.succeed(f"{psql} 'select count(*) from claims' | grep -qx 0")

    # Streaming: only chatable Agents are offered (the UI filters /api/agents on `chatable`). A message is answered at once and
    # the reply streams from the Run's events, through nginx as the UI reads it: a tool call first running, then finished, and
    # the reply growing word by word, a second message to the same Run arriving on the same stream.
    assert [a["name"] for a in get("") if a["chatable"]] == ["boss"]
    cid3 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
    status, m = chat_post(f"/api/conversations/{cid3}/messages", {"text": "$ sleep 5; echo streamed"})
    assert status == 202 and list(m) == ["run"], m
    r3 = m["run"]
    ferro.succeed(f"(curl -sN -m 120 -b /tmp/op2 {ui}/api/runs/{r3}/events > /tmp/sse &)")
    ferro.wait_until_succeeds("grep -q '\"result\":\"streamed' /tmp/sse && grep -q '\"text\":\"done\"' /tmp/sse")
    assert chat_post(f"/api/conversations/{cid3}/messages", {"text": "hello streaming world"}) == (202, {"run": r3})
    ferro.wait_until_succeeds("grep -q '\"text\":\"you said: hello streaming world\"' /tmp/sse")
    ferro.succeed(f"systemctl stop ferro-run-{r3}.service")
    ferro.wait_until_succeeds("grep -q 'event: end' /tmp/sse")
    items = lambda sse: [json.loads(l[5:]) for l in sse.splitlines() if l.startswith("data: {")]
    live = items(ferro.succeed("cat /tmp/sse"))
    calls = [e["item"] for e in live if e["item"]["type"] == "tool_call"]
    assert [(c["name"], c["args"], c["result"], c["is_error"]) for c in calls] == [("bash", {"command": "sleep 5; echo streamed"}, None, False), ("bash", {"command": "sleep 5; echo streamed"}, "streamed\n", False)], calls
    # A replay of the whole Run is what a late subscriber gets: every snapshot of the growing reply, then the finished message.
    replay = items(ferro.succeed(f"curl -sN -m 30 -b /tmp/op2 {ui}/api/runs/{r3}/events"))
    reply = [e["item"]["text"] for e in replay if e["item"]["type"] == "message" and e["item"]["role"] == "assistant" and e["item"]["text"].startswith("you ")]
    assert reply[0] == "you " and reply[-1] == "you said: hello streaming world" and len(reply) == 6 and all(b.startswith(a) for a, b in zip(reply, reply[1:])), reply
    assert [e["item"]["text"] for e in replay if e["item"]["type"] == "message" and e["item"]["role"] == "user"] == ["$ sleep 5; echo streamed", "hello streaming world"]
    ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {r3}\" | grep -qx failed")

    # The idle timeout (30 s here): the Chat Run ends by itself with its unit gone and its Workspace wiped, and the next message
    # resumes the Conversation in a new Run, with the earlier messages in the session file. A stream open on the Run sees
    # keep-alives at least every 15 s, so inside nginx's 60 s proxy_read_timeout, and then the end.
    cid4 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
    status, m = ask(cid4, "$ touch ~/leftover; echo remembered > ~/note")
    r4 = m["run"]
    u4 = ferro.succeed(f"{psql} \"select workspace_user from runs where id = {r4}\"").strip()
    ferro.succeed(f"test -e /home/{u4}/leftover")
    ferro.succeed(f"(curl -sN -m 120 -b /tmp/op2 {ui}/api/runs/{r4}/events > /tmp/sse-idle &)")
    ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where id = {r4}\" | grep -qx 'succeeded:settled'")
    ferro.succeed(f"test \"$(systemctl show -p LoadState --value ferro-run-{r4}.service)\" = not-found")
    ferro.succeed(f"test -z \"$(ls -A /home/{u4})\"")
    ferro.succeed(f"{psql} \"select ended_at - started_at >= interval '30 seconds' from runs where id = {r4}\" | grep -qx t")
    ferro.wait_until_succeeds("grep -q 'event: end' /tmp/sse-idle")
    ferro.succeed("grep -q '^:' /tmp/sse-idle")
    status, m = ask(cid4, "$ echo lines=$(wc -l < /conversation/session.jsonl) prior=$(grep -c 'rememb[e]red' /conversation/session.jsonl) $([ -e ~/leftover ] && echo leftover || echo clean)")
    assert status == 202 and m["run"] != r4, m
    assert tool_out(m["run"])[-1] == "lines=2 prior=1 clean\n", tool_out(m["run"])
    ferro.succeed(f"systemctl stop ferro-run-{m['run']}.service")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")

    # ask_operator. A Chat Run's Pi is started with the extension (`-e`; the Task Runs above were not), and the fake Pi, given a message
    # `ask <choice|text|confirm> <question>[ | <option>]...`, raises Pi's extension UI request and blocks until the response arrives.
    # The question is stored and offered by the API with its options (and is an item in the Run's events), the answer goes back to
    # Pi, which then goes on; a question nobody answers does not keep the Run past its idle timeout.
    cid5 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
    status, m = chat_post(f"/api/conversations/{cid5}/messages", {"text": "ask choice Which colour? | red | blue"})
    r5 = m["run"]
    assert status == 202
    questions = lambda: json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 {ui}/api/conversations/{cid5}/questions"))
    pending = lambda n: ferro.wait_until_succeeds(f"test $(curl -sf -b /tmp/op2 {ui}/api/conversations/{cid5}/questions | grep -o '\"kind\"' | wc -l) = {n}")
    pending(1)
    [q] = questions()
    assert q == {"run": r5, "id": q["id"], "kind": "choice", "title": "Which colour?", "options": ["red", "blue"]}, q
    u5 = ferro.succeed(f"{psql} \"select workspace_user from runs where id = {r5}\"").strip()
    assert re.search(r" -e /nix/store/[a-z0-9]+-ask-operator$", argv(u5).strip()) and "--session /conversation/session.jsonl" in argv(u5), argv(u5)
    ferro.fail(f"grep -q agent_settled /state/ferromancer/runs/{r5}.jsonl")  # Pi is blocked on the question
    ferro.succeed(f"{psql} \"select state from runs where id = {r5}\" | grep -qx running")
    events = lambda: [json.loads(l[5:]) for l in ferro.succeed(f"curl -sN -m 3 -b /tmp/op2 {ui}/api/runs/{r5}/events || true").splitlines() if l.startswith("data: {")]
    assert [e["item"] for e in events() if e["item"]["type"] == "question"] == [{"type": "question", "id": q["id"], "kind": "choice", "title": "Which colour?", "options": ["red", "blue"], "answer": None}]
    ans = lambda body, qid=q["id"], c=cid5: chat_post(f"/api/conversations/{c}/questions/{qid}/answer", body)
    ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' -H 'Content-Type: application/json' {ui}/api/conversations/{cid5}/questions/{q['id']}/answer -d '{{\"value\":\"red\"}}') = 403")  # no Origin: CSRF
    assert ans({"value": "red"}, "nope")[0] == 404 and ans({"value": "red"}, c=cid)[0] == 404, "not this question's"
    assert [ans(b)[0] for b in [{"value": "green"}, {"confirmed": True}, {}, {"value": "red", "cancelled": True}]] == [422] * 4  # not an answer to a choice
    assert questions() == [q]  # none of them took it
    assert ans({"value": "blue"}) == (204, "")
    assert ans({"value": "red"})[0] == 409  # answered already
    ferro.wait_until_succeeds(f"grep -q agent_settled /state/ferromancer/runs/{r5}.jsonl")
    assert tool_out(r5) == ["blue"], tool_out(r5)  # what Pi's tool returned to the Agent
    assert [json.loads(l) for l in ferro.succeed(f"grep extension_ui_response /state/ferromancer/runs/{r5}.jsonl").splitlines()] == [{"type": "extension_ui_response", "id": q["id"], "value": "blue"}]
    assert questions() == []
    assert [e["item"]["answer"] for e in events() if e["item"]["type"] == "question"][-1] == {"value": "blue"}
    assert "got: blue" in ferro.succeed(f"cat /state/ferromancer/runs/{r5}.jsonl")
    # The same Run (a Chat Run waits between messages) is asked again, with a confirmation and a free-text question. A pending question
    # is mid-turn, so the Run keeps its Workspace; it is asked for no answer by the timeout, 30 s after the last question, which aborts
    # the turn and ends the Run cleanly, the unit gone and the Workspace wiped, with the question no longer on offer.
    assert chat_post(f"/api/conversations/{cid5}/messages", {"text": "ask confirm Delete everything?"}) == (202, {"run": r5})
    pending(1)
    [q2] = questions()
    assert (q2["kind"], q2["title"], q2["options"]) == ("confirm", "Delete everything?", []), q2
    assert ans({"value": "yes"}, q2["id"])[0] == 422 and ans({"confirmed": False}, q2["id"]) == (204, "")
    ferro.wait_until_succeeds(f"grep -c agent_settled /state/ferromancer/runs/{r5}.jsonl | grep -qx 2")
    assert tool_out(r5)[-1] == "no", tool_out(r5)
    assert chat_post(f"/api/conversations/{cid5}/messages", {"text": "ask text What is your name?"}) == (202, {"run": r5})
    pending(1)
    [q3] = questions()
    assert (q3["kind"], q3["options"]) == ("text", []), q3
    ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where id = {r5}\" | grep -qx 'succeeded:idle: a question was never answered'")
    ferro.succeed(f"{psql} \"select r.ended_at - q.asked_at >= interval '30 seconds' from runs r join questions q on q.run = r.id where r.id = {r5} and q.id = '{q3['id']}'\" | grep -qx t")
    ferro.succeed(f"test \"$(systemctl show -p LoadState --value ferro-run-{r5}.service)\" = not-found")
    ferro.succeed(f"test -z \"$(ls -A /home/{u5})\"")
    assert questions() == [] and ans({"value": "Ada"}, q3["id"])[0] == 409  # its Run is over: nobody is left to hear it
    assert ans({"value": "x"}, q3["id"], 99999)[0] == 404

    # A Pi that ignores the abort. The idle timeout aborts the turn of a question nobody answers (30 s), and Pi then gets a bounded
    # grace period (30 s) to settle; this one never does, so the Run is failed, its unit stopped, its Workspace wiped and released.
    cid6 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
    status, m = chat_post(f"/api/conversations/{cid6}/messages", {"text": "deaf ask text Anyone there?"})
    r6 = m["run"]
    assert status == 202
    ferro.wait_until_succeeds(f"test $(curl -sf -b /tmp/op2 {ui}/api/conversations/{cid6}/questions | grep -o '\"kind\"' | wc -l) = 1")
    u6 = ferro.succeed(f"{psql} \"select workspace_user from runs where id = {r6}\"").strip()
    ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where id = {r6}\" | grep -qx 'failed:abort timed out'")
    ferro.succeed(f"{psql} \"select r.ended_at - q.asked_at >= interval '60 seconds' from runs r join questions q on q.run = r.id where r.id = {r6}\" | grep -qx t")
    ferro.succeed(f"test \"$(systemctl show -p LoadState --value ferro-run-{r6}.service)\" = not-found")
    ferro.succeed(f"test -z \"$(ls -A /home/{u6})\"")
    ferro.fail(f"pgrep -u {u6} fake-pi")
    assert json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 {ui}/api/conversations/{cid6}/questions")) == []

    # Chat Runs do not starve Task Runs. Two Chat Runs fill the pool, one idle and one mid-turn, and two issues are assigned to
    # `dev`. The sweep finds no Workspace and so asks the idle Chat Run to end, long before its 30 s are up, and the first issue's
    # Run takes the Workspace. The busy one is not touched (its turn finishes), is ended once idle, and the second issue's Run follows.
    ferro.succeed("touch /run/hold")
    ferro.succeed(bot("boss", "/orgs/ferro/repos", '{"name":"r7","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
    for t in ["first", "second"]:
        ferro.succeed(bot("boss", "/repos/ferro/r7/issues", f'{{"title":"{t}"}}') + " | grep -q 201")
    idle_run = ask(chat_post("/api/conversations", {"agent": "boss"})[1]["id"], "$ echo idle")[1]["run"]
    cid_busy = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
    status, m = chat_post(f"/api/conversations/{cid_busy}/messages", {"text": "$ sleep 15; echo busy"})
    busy_run = m["run"]
    assert status == 202 and ferro.succeed(f"{psql} 'select count(*) from runs where ended_at is null'").strip() == "2"  # the pool is full
    for n in [1, 2]:
        ferro.succeed(bot("boss", f"/repos/ferro/r7/issues/{n}", '{"assignees":["dev"]}') + " -X PATCH | grep -q 201")
    ended = lambda r: f"{psql} \"select state from runs where id = {r}\" | grep -qx succeeded"
    early = lambda r, secs: f"{psql} \"select ended_at - started_at < interval '{secs} seconds' from runs where id = {r}\" | grep -qx t"
    ferro.wait_until_succeeds(ended(idle_run))
    ferro.succeed(early(idle_run, 30))
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/r7'\") = 1")
    ferro.succeed(f"{psql} \"select state from runs where id = {busy_run}\" | grep -qx running")  # mid-turn, through at least one sweep that wanted its Workspace
    ferro.wait_until_succeeds(f"grep -q agent_settled /state/ferromancer/runs/{busy_run}.jsonl")
    assert tool_out(busy_run)[-1] == "busy\n", tool_out(busy_run)
    ferro.wait_until_succeeds(ended(busy_run))
    ferro.succeed(early(busy_run, 37))  # its turn, then 30 s idle, would take longer than that
    ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/r7'\") = 2")
    for n in [1, 2]:
        ferro.succeed(bot("boss", f"/repos/ferro/r7/issues/{n}", '{"state":"closed"}') + " -X PATCH | grep -q 201")  # or they would start again
    ferro.succeed("rm /run/hold")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")

    # The backend's user has no systemd rights of its own: not as root, another system user or no user, not under
    # another unit name, and it cannot touch gitea, postgresql or nginx. Its one way in is the ferro-run helper.
    be = "sudo -u ferromancer "
    ferro.fail(be + "systemd-run --system --unit=ferro-run-98 -p User=root true")
    ferro.fail(be + "systemd-run --system --unit=ferro-run-98 -p User=gitea true")
    ferro.fail(be + "systemd-run --system --unit=ferro-run-98 true")
    ferro.fail(be + "systemd-run --system --unit=evil -p User=pool1 true")
    for u in ["gitea", "postgresql", "nginx"]:
        for verb in ["stop", "restart", "reload"]:
            ferro.fail(be + f"systemctl {verb} {u}")
        ferro.fail(be + f"systemctl set-property {u} CPUWeight=1")
        ferro.succeed(f"systemctl is-active {u}")
    ferro.fail(be + "systemctl start ferro-run-98.service")
    ferro.fail(be + "systemctl kill ferromancer")
    helper = ferro.succeed(be + "sudo -n -l | grep -o '/nix/store/[^ ]*ferro-run$'").strip()
    sudo = be + "sudo -n " + helper
    ferro.succeed(sudo + " start 98 pool1 dev -- true")  # control: the helper does start a pool user's Run
    ferro.succeed(sudo + " start 98 pool1 dev -- sh -c 'test \"$1\" = \"$2\"' sh '%h ''${HOME} $$ $1' '%h ''${HOME} $$ $1'")  # no specifier or variable is expanded in an argument
    for refused in ["start 98 root dev -- id", "start 98 gitea dev -- id", "start 98 \"\" dev -- id", "start 98 pool9 dev -- id", "start 98 pool1 dev id",
                    "start 98 pool1 ghost -- id", "start 98 pool1 dev chat -- id", "start 98 pool1 dev chat x -- id", "start 98 pool1 dev chat ../1 -- id", "start 98 pool1 dev chat 1 id", "start 98 pool1 /nix/store -- id", "start 98 pool1 -- id", "start evil pool1 dev -- id", "stop gitea", "stop 1.service", "restart 98"]:
        ferro.fail(sudo + " " + refused)
    ferro.fail(be + "sudo -n /run/current-system/sw/bin/id")  # no other root command
    ferro.fail("sudo -u pool1 sudo -n " + helper + " start 98 pool1 -- true")  # nor may a Workspace use it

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
