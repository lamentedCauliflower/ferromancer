# The first lines of the boot test: Gitea comes up on its own, and with the real key generation (ticket 121): the guest's preStart made the JWT signing key
# before Gitea looked, so a hard stop leaves no key or a whole one (ticket 109) rather than the zero-length file Gitea's own write leaves. Gitea refuses to
# start on a key it cannot parse, so its being up says this one loads.
ferro.wait_for_unit("gitea.service")
key = "/state/gitea/data/jwt/private.pem"
ferro.succeed(f"head -c 27 {key} | grep -qx -- '-----BEGIN PRIVATE KEY-----'")
ferro.succeed(f"test $(wc -c < {key}) -gt 3000")  # a 4096-bit PKCS#8 key is ~3.2 kB (Gitea's own, unreached, makes a 2048-bit one)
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
assert before.startswith("19|"), before  # 0001 to 0019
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
for n in agents:
    ferro.wait_until_succeeds(tok.format(n) + " | grep -q .")
tokens_before = tokens()
# Every Agent is a true Gitea Bot, whatever else it is: no password, no login. Gitea refuses to give a Bot one.
for n in agents + ["squat", "ghoul"]:
    ferro.wait_until_succeeds(f"curl -sf -u op:hunter2hunter2 {gitea}/users/{n} | grep -q '\"type\":\"Bot\"'")
for n in agents:
    ferro.fail(f"curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' {gitea}/admin/users/{n} -X PATCH -d '{{\"password\":\"agent-pass-123\"}}'")
# Their tokens, by id: a restart must not make or replace any.
held_before = held()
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
agit = lambda n: f"cd /tmp && rm -rf agit-{n} && git clone -q http://{n}:$({tok.format(n)})@127.0.0.1/gitea/ferro/r1.git agit-{n} && cd agit-{n} && echo {n} > {n} && git add {n} && {git} commit -qm {n} && git push origin HEAD:refs/for/main -o topic={n}"
# AGit opens no pull request at all (ticket 101). Gitea has no setting to turn it off: it is on whenever git supports
# proc-receive, and its pre-receive path asks only for pull request read, which a reviewer has. The global git config
# hides `refs/for`, so git refuses the push. (plan never gets that far: its token has no write:repository, so Gitea answers
# the push at info/refs; rev and dev get past that and Gitea's hook, and git answers for the hidden ref.) A branch push and
# a pull request is the way.
ferro.fail(agit("plan"))
for n in ["rev", "dev"]:
    status, out = ferro.execute(agit(n) + " 2>&1")
    assert status != 0 and "deny updating a hidden ref" in out, out
assert len(json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r1/pulls"))) == 1, "AGit opened one"
# An implementer's pull request, the way there is now: a branch, then a pull request for it. Number 2, where AGit's was.
ferro.succeed(bot("dev", "/repos/ferro/r1/branches", '{"new_branch_name":"dev-new"}') + " | grep -q 201")
ferro.succeed(bot("dev", "/repos/ferro/r1/contents/g", '{"branch":"dev-new","content":"aGk="}') + " | grep -q 201")
ferro.succeed(bot("dev", "/repos/ferro/r1/pulls", '{"head":"dev-new","base":"main","title":"t2"}') + " | grep -q 201")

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

unhealthy_ghoul()

# A requested pass that fails is answered 500 with what failed, not 204 (ticket 131): with the Operator's token gone, provisioning cannot run, so
# `sweeps()` fails the check instead of passing for a pass whose provisioning never happened. The token comes back from bootstrap, as after a lost one.
tfile = "/state/ferromancer-oauth/admin-token"  # the Operator's token (ticket 65); its scopes are checked further down
ferro.succeed(f"rm {tfile}")
ferro.systemctl("restart ferromancer")
ferro.wait_for_open_port(8080)  # the ctl socket is bound before it, so a connect is not what fails below
# One request, its body then its status: 500, and the body says what failed.
asked = ferro.succeed("sudo -u ferromancer curl -s -w '%{http_code}' --unix-socket /run/ferromancer/ctl.sock -X POST http://x/pass")
assert asked.endswith("500") and "provisioning failed, retrying:" in asked, asked
ferro.systemctl("restart ferromancer-bootstrap")
sweeps(1)  # the token is back: a requested pass goes through again

# A new repo gets main protected within a sweep; an implementer can neither push to main nor merge, even approved.
prot = "/repos/ferro/r1/branch_protections/main"
ferro.wait_until_succeeds(op + prot)
# Provisioning and the sweep write to Gitea only on drift. Rewriting a protection rule, even unchanged, makes Gitea mark
# the PR "checking" for a moment and a merge then gets 405; so with nothing drifting, no team, membership or rule is written.
writes = "journalctl -u gitea --no-pager | grep -cE 'completed (PATCH|PUT|DELETE) /api/v1/(teams/|repos/ferro/r1/branch_protections)'"
before_writes = ferro.succeed(writes)
sweeps(3)  # nothing is to happen, so there is no state to wait for
assert ferro.succeed(writes) == before_writes, "a sweep wrote a team, membership or protection rule that was already right"
ferro.fail("cd /tmp/agit-dev && git push origin HEAD:main")
merge, ok = '{"Do":"merge"}', " | grep -q '^2'"
ferro.fail(bot("rev", "/repos/ferro/r1/pulls/1/merge", merge) + ok)  # one approval required
# A reviewer never pushes (ticket 92): the `**` rule's push whitelist leaves it out, so it can change no pull request branch and make no branch. The implementer's push is the control.
# Before the approval below: once approved the pull request joins the Merge Queue, which merges it within a sweep and takes branch b with it.
push = lambda n, ref: f"cd /tmp && rm -rf push-{n} && git clone -q http://{n}:$({tok.format(n)})@127.0.0.1/gitea/ferro/r1.git push-{n} && cd push-{n} && (git checkout -q {ref} 2>/dev/null || git checkout -q -b {ref}) && echo {n} > {n} && git add {n} && {git} commit -qm {n} && git push origin HEAD:refs/heads/{ref}"
ferro.succeed(push("dev", "dev-new"))
for ref in ["b", "rev-new"]:
    status, out = ferro.execute(push("rev", ref) + " 2>&1")
    assert status != 0 and f"Not allowed to push to protected branch {ref}" in out, out  # the clone worked; Gitea refuses the push
ferro.succeed(bot("rev", "/repos/ferro/r1/pulls/1/reviews", '{"event":"APPROVED"}') + ok)
ferro.fail(bot("dev", "/repos/ferro/r1/pulls/1/merge", merge) + ok)  # approved, but not on the merge whitelist
ferro.fail(bot("rev", "/repos/ferro/r1/pulls/1/merge", merge) + ok)  # approved, and no reviewer may merge: Ferromancer does, from the Merge Queue (ADR 0005)
ferro.wait_until_succeeds(op + "/repos/ferro/r1/pulls/1 | grep -q '\"merged\":true'")
ferro.succeed(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/repos/ferro/r1/branches/b) = 404")  # the merged pull request's head branch went with it (ticket 101)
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
ferro.succeed(op + "/repos/ferro/r1/issues/2 -X PATCH -d '{\"assignees\":[\"op\"]}'")  # the Operator's, so out of the Merge Queue: the sweep cannot merge it before the owner tries
ferro.succeed(bot("rev", "/repos/ferro/r1/pulls/2/reviews", '{"event":"APPROVED"}') + ok)
ferro.fail(bot("boss", "/repos/ferro/r1/pulls/2/merge", merge) + ok)
ferro.fail(f"cd /tmp && rm -rf own && git clone -q http://boss:$({tok.format('boss')})@127.0.0.1/gitea/ferro/r1.git own && cd own && echo x > x && git add x && {git} commit -qm x && git push origin HEAD:main")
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
sweeps(2)  # nothing is to be made or replaced
assert tokens() == tokens_before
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
sweeps(2)  # the retries leave it be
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
    sweeps(3)  # no Run is to start
    assert ferro.succeed(f"{psql} \"select count(*) from runs where agent = '{n}'\"").strip() == "0"
ferro.succeed(bot("boss", "/repos/ferro/r1/issues/4", '{"state":"closed"}') + " -X PATCH | grep -q 201")

# The Config Mirror: the org's `config` repository, regenerated from Nix on every pass with every Agent and no secret;
# a pass that changes nothing makes no commit. Agents read it and open issues on it, but cannot push or open pull requests.
mirror = "/repos/ferro/config"
raw = lambda path: ferro.succeed(op + f"{mirror}/raw/{path}?ref=main")
commits = lambda: len(json.loads(ferro.succeed(op + f"{mirror}/commits?limit=50")))
everyone = ["boss", "dev", "rev", "rev2", "plan", "squat", "ghoul", "capped", "spender", "timer", "nokey", "badmodel"]
ferro.wait_until_succeeds(op + f"{mirror}/raw/AGENTS.md?ref=main")
index = raw("AGENTS.md")
for n in everyone:
    assert f"- [{n}](agents/{n}.md), " in index, index
assert "- [rev](agents/rev.md), reviewer: reviews\n" in index, index
dev_md = raw("agents/dev.md")
for line in ["Role: implementer", "Description: builds", "Reports to: boss", "Skills: ferro, coding-standards, implement, tdd, resolve, hi", "Tools excluded: bash", "DEV-PROMPT"]:
    assert line in dev_md, dev_md
assert "Reports to: none" in raw("agents/boss.md") and "Skills: ferro, coding-standards, grill-with-docs, to-spec, domain-modeling" in raw("agents/boss.md")
ferro.succeed("cd /tmp && rm -rf cfg && git clone -q http://op:hunter2hunter2@127.0.0.1/gitea/ferro/config.git cfg")
ferro.succeed("test $(ls /tmp/cfg/agents | wc -l) = " + str(len(everyone)))
ferro.fail("grep -rIlE 'sk-test|sk-other|hunter2|host-secrets|apiKey|password' /tmp/cfg --exclude-dir=.git")
for n in agents:
    ferro.fail(f"grep -rIlF \"$({tok.format(n)})\" /tmp/cfg --exclude-dir=.git")
ferro.succeed(op + mirror + " | grep -q '\"has_pull_requests\":false'")
# Read yes (a clone), push no (to main or any other branch, by git or the API), pull request no, issue yes.
for n in ["dev", "boss"]:
    clone = f"cd /tmp && rm -rf cfg-{n} && git clone -q http://{n}:$({tok.format(n)})@127.0.0.1/gitea/ferro/config.git cfg-{n} && cd cfg-{n} && echo {n} > {n} && git add {n} && {git} commit -qm {n}"
    ferro.succeed(clone)
    ferro.fail(f"cd /tmp/cfg-{n} && git push origin HEAD:main")
    ferro.fail(f"cd /tmp/cfg-{n} && git push origin HEAD:refs/heads/{n}")
    ferro.fail(bot(n, mirror + "/contents/x", '{"content":"aGk=","branch":"main"}') + " -X POST | grep -q '^2'")
    ferro.fail(bot(n, mirror + "/contents/x", '{"content":"aGk=","branch":"x","old_branch":"main"}') + " -X POST | grep -q '^2'")
    ferro.fail(bot(n, mirror + "/pulls", '{"head":"main","base":"main","title":"t"}') + " | grep -q '^2'")
ferro.succeed(bot("dev", mirror + "/issues", '{"title":"hire a planner","assignees":["op"]}') + " | grep -q 201")
ferro.fail("journalctl -u ferromancer --no-pager | grep -qF 'reading ferro/config failed, skipping it this sweep'")  # the sweep reads the repo without a skip line
# Tags: only the Operator may push or delete one, on a work repo and on the Config Mirror alike (Gitea has no admin bypass for
# tags, so the rule names the Operator). The rule is made once and left alone by sweeps and restarts.
tag_rules = lambda r: ferro.succeed(op + f"/repos/ferro/{r}/tag_protections")
tag_writes = "journalctl -u gitea --no-pager | grep -cE 'completed (PATCH|PUT|DELETE) /api/v1/repos/ferro/(r1|config)/tag_protections' || true"
for r, mine in [("r1", "/tmp/agit-dev"), ("config", "/tmp/cfg-dev")]:
    ferro.wait_until_succeeds(op + f"/repos/ferro/{r}/tag_protections | grep -qF '\"name_pattern\":\"*\",\"whitelist_usernames\":[\"op\"],\"whitelist_teams\":[]'")
    ferro.succeed(f"cd /tmp && rm -rf optag-{r} && git clone -q http://op:hunter2hunter2@127.0.0.1/gitea/ferro/{r}.git optag-{r} && cd optag-{r} && git tag v1 && git push origin v1")
    ferro.succeed(op + f"/repos/ferro/{r}/tags | grep -q '\"name\":\"v1\"'")
    ferro.fail(f"cd {mine} && git tag a1 && git push origin a1")  # an Agent cannot make a tag ...
    ferro.fail(f"cd {mine} && git push origin :refs/tags/v1")  # ... nor delete one
    ferro.fail(bot("dev", f"/repos/ferro/{r}/tags", '{"tag_name":"a2","target":"main"}') + " | grep -q '^2'")
    ferro.fail(bot("dev", f"/repos/ferro/{r}/tags/v1") + " -X DELETE | grep -q '^2'")
    ferro.fail(op + f"/repos/ferro/{r}/tags | grep -qE '\"name\":\"a[12]\"'")
    ferro.succeed(op + f"/repos/ferro/{r}/tags | grep -q '\"name\":\"v1\"'")
rules_before, tag_writes_before = [tag_rules(r) for r in ["r1", "config"]], ferro.succeed(tag_writes)
# Edited behind Ferromancer's back (a changed file, a stray one), it is put back by one commit at the next pass, which needs no restart:
# the restart below is only this check's clock.
trees = "journalctl -u gitea --no-pager | grep -c 'completed GET /api/v1/repos/ferro/config/git/trees'"
sha = json.loads(ferro.succeed(op + f"{mirror}/contents/AGENTS.md?ref=main"))["sha"]
files = [{"operation": "update", "path": "AGENTS.md", "content": "eA==", "sha": sha}, {"operation": "create", "path": "agents/gone.md", "content": "eA=="}]
ferro.succeed(op + mirror + f"/contents -d {shlex.quote(json.dumps({'branch': 'main', 'message': 'tamper', 'files': files}))}")
n_before = commits()
seen = int(ferro.succeed(trees))
ferro.systemctl("restart ferromancer")
ferro.wait_until_succeeds(f"test $({trees}) -gt {seen}")
ferro.wait_until_succeeds(op + f"{mirror}/raw/AGENTS.md?ref=main | grep -q reviews")
ferro.fail(op + f"{mirror}/raw/agents/gone.md?ref=main")
assert raw("AGENTS.md") == index and commits() == n_before + 1
# A start with nothing to change makes no commit.
seen = int(ferro.succeed(trees))
ferro.systemctl("restart ferromancer")
ferro.wait_until_succeeds(f"test $({trees}) -gt {seen}")
sweeps(1)  # the pass after the restart: nothing to change, so no commit
assert commits() == n_before + 1
assert [tag_rules(r) for r in ["r1", "config"]] == rules_before and ferro.succeed(tag_writes) == tag_writes_before, "a sweep or restart rewrote a tag rule that was already right"

# Secrets: the backend has no credentials at all (the Operator's password is bootstrap's alone, ticket 65; provider keys go to
# Runs alone, so a missing one does not stop it); a pool user can read neither the files nor bootstrap's copy.
# (`systemctl show -p LoadCredential` prints [unprintable] for any unit, empty or not, so the unit file is read.)
ferro.fail("systemctl cat ferromancer | grep -i credential")
ferro.succeed("systemctl cat ferromancer-bootstrap | grep -q 'LoadCredential=operator-password'")
ferro.fail("ls /run/credentials/ferromancer.service")
ferro.fail("sudo -u ferromancer cat /run/host-secrets/op /run/host-secrets/anthropic")
ferro.fail("sudo -u pool1 cat /run/host-secrets/op /run/host-secrets/anthropic")
ferro.fail("sudo -u pool1 cat /run/credentials/ferromancer-bootstrap.service/operator-password")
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

# Ferromancer's own token (ticket 65): bootstrap minted `ferromancer` on the Operator's account, with its scopes, into a file only the backend's group reads.
scopes = ["write:admin", "write:issue", "write:organization", "write:repository", "write:user"]
op_tokens = lambda: json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/users/op/tokens"))
op_ids = lambda: sorted(t["id"] for t in op_tokens())  # not the whole list: Gitea stamps a token with when it was last used
mine = lambda: [t for t in op_tokens() if t["name"] == "ferromancer"]
as_ferro = lambda path="/user": f"curl -s -o /dev/null -w '%{{http_code}}' -H \"Authorization: token $(cat {tfile})\" {gitea}{path}"
assert ferro.succeed(f"stat -c '%a %U:%G' {tfile}").strip() == "640 gitea:ferromancer"
ferro.succeed(f"sudo -u ferromancer cat {tfile}")
ferro.fail(f"sudo -u pool1 cat {tfile}")
assert len(mine()) == 1 and sorted(mine()[0]["scopes"]) == scopes, mine()
assert ferro.succeed(as_ferro()) == "200" and ferro.succeed(as_ferro("/admin/users")) == "200"
secret_before, op_before = ferro.succeed(f"cat {tfile}"), op_ids()
ferro.systemctl("restart ferromancer-bootstrap")  # the working token is reused: same secret, no new token
assert ferro.succeed(f"cat {tfile}") == secret_before and op_ids() == op_before

# Two-factor auth on the Operator. Gitea can enroll TOTP only in its web UI, so a `two_factor` row stands in for it (it is what Gitea
# looks up): the password stops working over the API, and with it nothing of Ferromancer's, bootstrap included. Even with the token file lost
# (re-minted by the CLI, the old token dropped), and an Agent's token missing (minted again through the tokens API, which wants Basic auth).
basic = f"curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/user"
assert ferro.succeed(basic) == "200"
ferro.succeed("""sudo -u gitea psql -d gitea -c "insert into two_factor (uid, secret, scratch_salt, scratch_hash, last_used_passcode, created_unix, updated_unix) values ((select id from \\"user\\" where lower_name = 'op'), 'x', 'x', 'x', '', 0, 0)" """)
assert ferro.succeed(basic) != "200", "the password still works with 2FA enrolled"
ferro.systemctl("restart ferromancer-bootstrap")
assert ferro.succeed(f"cat {tfile}") == secret_before
ferro.succeed(f"rm {tfile}")
ferro.systemctl("restart ferromancer-bootstrap")
secret_after = ferro.succeed(f"cat {tfile}")
assert secret_after != secret_before and ferro.succeed(f"stat -c '%a %U:%G' {tfile}").strip() == "640 gitea:ferromancer"
assert ferro.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' -H 'Authorization: token {secret_before.strip()}' {gitea}/user") == "401"
assert ferro.succeed(as_ferro()) == "200"
old_dev = sql("select token from agent_tokens where agent = 'dev'")
sql("delete from agent_tokens where agent = 'dev'")
ferro.systemctl("restart ferromancer")
ferro.wait_until_succeeds(f"test -n \"$({psql} \"select token from agent_tokens where agent = 'dev'\")\"")
assert sql("select token from agent_tokens where agent = 'dev'") != old_dev
ferro.wait_until_succeeds(health("dev") + " | grep -qx 'true:none'")
assert ferro.succeed(bot("dev", "/user")) == "200"
ferro.succeed("""sudo -u gitea psql -d gitea -c "delete from two_factor" """)
assert ferro.succeed(basic) == "200"
op_after = op_ids()
assert len(mine()) == 1 and len(op_after) == len(op_before), "a token was left behind"

# Clone, push and fetch through the sub-path, including an escaped branch name.
api = "curl -sf -u op:hunter2hunter2 -H 'Content-Type: application/json' http://127.0.0.1/gitea/api/v1"
ferro.succeed(api + "/user/repos -d '{\"name\":\"r\",\"auto_init\":true,\"default_branch\":\"main\"}' | grep -q '\"clone_url\":\"http://localhost/gitea/op/r.git\"'")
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
assert ferro.succeed(f"cat {tfile}") == secret_after, "a reboot replaced the token file"
assert op_ids() == op_after, "a reboot made a new token"
ferro.succeed("curl -sf -u op:hunter2hunter2 http://127.0.0.1/gitea/api/v1/user")
assert ferro.succeed(org) == org_before
