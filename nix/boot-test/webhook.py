# The webhook wake-up (ticket 31, ADR 0004): Gitea's system webhook only wakes the sweep early. The periodic sweep is 600 s here, so whatever
# happens within the generous bounds below was woken by a delivery. The sweep stays the truth: with the hook gone, a short periodic sweep still starts Runs.
# Its sleeps are not sweeps going by and must not become `sweeps(n)` (ticket 114): with the periodic pass 600 s away, a delivery is the only thing that
# explains what happens seconds after an assignment, and `sweeps(1)` would run a pass on request and explain it away.
import hashlib
import hmac
import time

up()
ferro.wait_until_succeeds(op + "/repos/ferro/config/branch_protections | grep -q '\"rule_name\"'")  # the first pass has provisioned and protected
ferro.sleep(8)  # and swept: the next periodic pass is 600 s away
hooks = lambda: json.loads(ferro.succeed(op + "/admin/hooks"))

# Time proves nothing under load (16 VMs at once): what proves a delivery did the waking is the periodic sweep being 600 s away, so a Run that starts within the generous
# bounds below (120 s) cannot be the periodic one, and the backend's "woken early" line for the sweep it started in.
woken = lambda: int(ferro.succeed("journalctl -u ferromancer --no-pager | grep -c 'sweep: woken early' || true"))

# Bootstrap made one system hook, to the backend's loopback, with the events the wake-up needs, and the secret only the backend's group reads.
[hook] = hooks()
assert (hook["name"], hook["active"], hook["config"]["url"], hook["config"]["content_type"]) == ("ferromancer", True, "http://127.0.0.1:8080/api/hooks/gitea", "json"), hook
assert sorted(hook["events"]) == ["issue_assign", "pull_request_assign", "pull_request_review_request", "repository"], hook
assert ferro.succeed("stat -c '%a %U:%G' /state/ferromancer-oauth/webhook-secret").strip() == "640 gitea:ferromancer"
secret = ferro.succeed("cat /state/ferromancer-oauth/webhook-secret").strip()
assert len(secret) == 48, secret
# Bootstrap changes a hook only when it differs: again, the same hook; a deleted one is made again (below, once the hook is not wanted).
ferro.succeed("systemctl restart ferromancer-bootstrap")
assert [h["id"] for h in hooks()] == [hook["id"]]

# The endpoint authenticates by the HMAC alone: no Origin (Gitea sends none) passes the same-origin check, and anything unsigned or wrongly signed is refused.
sign = lambda body, key=secret: hmac.new(key.encode(), body.encode(), hashlib.sha256).hexdigest()
def deliver(url, body="{}", sig=None, more=""):
    header = f"-H 'X-Gitea-Signature: {sig}'" if sig is not None else ""
    return ferro.execute(f"curl -s -m 5 -o /dev/null -w '%{{http_code}}' -X POST {more} {header} -H 'Content-Type: application/json' -d '{body}' {url}")[1].strip()  # 000: no connection
direct = "http://127.0.0.1:8080/api/hooks/gitea"
assert deliver(direct) == "401"  # unsigned
assert deliver(direct, sig="0" * 64) == "401"  # wrong
assert deliver(direct, sig=sign("{}", "not-the-secret")) == "401"  # signed under another secret
assert deliver(direct, sig=sign('{"x":1}')) == "401"  # a signature of another body
assert deliver(direct, more=f"-H 'X-Hub-Signature-256: sha256={sign('{}')}'") == "401"  # only Gitea's own header counts
assert deliver(direct, sig=sign("{}")) == "204"  # right
assert deliver(direct, sig=sign("{}"), more="-H 'Origin: http://evil.example'") == "204"  # the same-origin layer is not in its way

# nginx does not publish it, on the guest's own address as an outside machine would see it; the backend listens on the loopback only.
assert deliver(f"http://{ferro_ip}/api/hooks/gitea", sig=sign("{}")) == "404"
assert deliver(f"http://{ferro_ip}:8080/api/hooks/gitea", sig=sign("{}")) == "000"

# A repository an owner Agent creates is protected within seconds, and the admin Gitea gave its creator is gone, so its push to main is refused.
t0 = time.monotonic()
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r2","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.wait_until_succeeds(op + "/repos/ferro/r2/branch_protections/main | grep -q '\"required_approvals\":1'")
ferro.wait_until_succeeds(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/repos/ferro/r2/collaborators/boss) = 404")
protected = time.monotonic() - t0
print(f"repository protected {protected:.1f}s after its creation")
assert protected < 120, protected  # the periodic pass is 600 s away
ferro.succeed(f"cd /tmp && git clone -q http://boss:$({tok.format('boss')})@127.0.0.1/gitea/ferro/r2.git r2 && cd r2 && echo x > x.txt && git add x.txt && {git} commit -qm x")
ferro.fail("cd /tmp/r2 && git push origin HEAD:main")

# A Run starts within seconds of an assignment (the fake Pi's Run closes r2#2 at the end, or the item would start again).
ferro.succeed(boss("/repos/ferro/r2/issues", '{"title":"blocker"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/r2/issues", '{"title":"build it"}', "POST") + " | grep -q 201")
task = "select count(*) from runs where repo = 'ferro/r2' and issue = 2"
assert ferro.succeed(f"{psql} \"{task}\"").strip() == "0"
t0, wakes = time.monotonic(), woken()
ferro.succeed(boss("/repos/ferro/r2/issues/2", '{"assignees":["dev"]}', "PATCH") + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} \"{task}\") = 1")
started = time.monotonic() - t0
print(f"Run started {started:.1f}s after the assignment")
assert started < 120 and woken() > wakes, (started, wakes, woken())  # woken by the delivery, long before the periodic sweep
ferro.wait_until_succeeds(f"test $({psql} \"{task} and state = 'succeeded'\") = 1")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")

# A review request wakes the sweep too, which starts the review once the request has stood quiet (5 s, ticket 96), not at the next periodic sweep.
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r5","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/r5/issues", '{"title":"ship it"}', "POST") + " | grep -q 201")
ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/r5.git r5 && cd r5 && git checkout -q -b feat && echo from-the-pr > pr.txt && git add pr.txt && {git} commit -qm feat && git push -q origin feat")
ferro.succeed(bot("dev", "/repos/ferro/r5/pulls", json.dumps({"head": "feat", "base": "main", "title": "ship", "body": "Closes #1"})) + " | grep -q 201")  # number 2
review_runs = "select count(*) from runs where repo = 'ferro/r5' and issue = 2 and trigger = 'review'"
t0, wakes = time.monotonic(), woken()
ferro.succeed(bot("dev", "/repos/ferro/r5/pulls/2/requested_reviewers", '{"reviewers":["rev"]}') + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} \"{review_runs}\") = 1")
reviewed = time.monotonic() - t0
print(f"review Run started {reviewed:.1f}s after the request")
assert 4 < reviewed < 120 and woken() > wakes, (reviewed, wakes, woken())  # after the quiet, long before the periodic sweep
ferro.wait_until_succeeds(f"test $({psql} \"{review_runs} and state = 'succeeded'\") = 1")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
ferro.wait_until_succeeds(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r5/pulls/2 | grep -q '\"merged\":true'")  # the reviewer's own merge was refused: the Merge Queue merged it

# No Agent-made webhooks (ticket 97). An owner Agent is its new repo's admin until the protection runs, and adds hooks to loopback services at once: the backend, nginx,
# Postgres' port, ::1. Gitea records no creator, so the protection deletes every repo hook and every org hook, and none stays to fire on later events.
targets = ["http://127.0.0.1:8080/", "http://127.0.0.1:80/", "http://127.0.0.1:5432/", "http://[::1]:80/"]
hook_body = lambda url: json.dumps({"type": "gitea", "active": True, "events": ["issues"], "config": {"url": url, "content_type": "json"}})
# With the backend frozen, so the window before the protection is certain: Gitea's repository-created delivery waits in the socket, and is answered once it thaws.
paused(boss("/orgs/ferro/repos", '{"name":"r6","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201",
       *[boss("/repos/ferro/r6/hooks", hook_body(url), "POST") + " | grep -q 201" for url in targets],  # made while the creator is still admin
       boss("/orgs/ferro/hooks", hook_body(targets[0]), "POST") + " | grep -q 403")  # an Agent is no org owner
ferro.wait_until_succeeds(op + "/repos/ferro/r6/hooks | grep -qx '\\[\\]'")  # within one pass
ferro.wait_until_succeeds(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/repos/ferro/r6/collaborators/boss) = 404")
gitea_sql = lambda q: ferro.succeed(f"sudo -u gitea psql -d gitea -Atc \"{q}\"").strip()
tasks = gitea_sql("select count(*) from hook_task")
ferro.succeed(boss("/repos/ferro/r6/issues", '{"title":"after"}', "POST") + " | grep -q 201")
ferro.sleep(5)  # a delivery would be queued and attempted by now
assert gitea_sql("select count(*) from hook_task") == tasks  # no hook, no delivery
assert gitea_sql("select count(*) from webhook where not is_system_webhook") == "0"
# The system hook still delivers: its last delivery (r6's creation) got the backend's 204.
assert gitea_sql("select is_succeed from hook_task where hook_id = (select id from webhook where is_system_webhook) order by id desc limit 1") == "t"

# The sweep strips them as well: hooks the Operator adds to a repo and to the org are gone after the next pass.
ferro.succeed(op + "/repos/ferro/r6/hooks -d '" + hook_body(targets[1]) + "'")
ferro.succeed(op + "/orgs/ferro/hooks -d '" + hook_body(targets[1]) + "'")
assert gitea_sql("select count(*) from webhook where not is_system_webhook") == "2"
ferro.systemctl("restart ferromancer")
ferro.wait_until_succeeds("test \"$(sudo -u gitea psql -d gitea -Atc 'select count(*) from webhook where not is_system_webhook')\" = 0")

# Why a hook left behind would not matter much either: Gitea only delivers to the system hook's address (strict egress, exact IP and port). Hooks of a repo Ferro does not manage
# (the Operator's own) show it: nginx, ::1 and the next port are all refused by the policy, none reaches the service.
ferro.succeed(op + "/user/repos -d '{\"name\":\"probe\"}'")
for url in targets[1:]:
    ferro.succeed(op + "/repos/op/probe/hooks -d '" + hook_body(url) + "'")
ferro.succeed(op + "/repos/op/probe/issues -d '{\"title\":\"x\"}'")
ferro.wait_until_succeeds("test \"$(sudo -u gitea psql -d gitea -Atc \"select count(*) from hook_task where is_delivered and not is_succeed and response_content like '%allowed HTTP servers%'\")\" = 3")

# The sweep is the truth: with the hook deleted and the periodic sweep short, a Run still starts on the next sweep.
for h in hooks():
    ferro.succeed(op + f"/admin/hooks/{h['id']} -X DELETE")
assert hooks() == []
ferro.succeed("mkdir -p /run/systemd/system/ferromancer.service.d && printf '[Service]\\nEnvironment=FERRO_SWEEP_SECS=3\\n' > /run/systemd/system/ferromancer.service.d/sweep.conf && systemctl daemon-reload && systemctl restart ferromancer")
ferro.wait_for_open_port(8080)
ferro.sleep(8)  # the first pass is over: what starts a Run now is a periodic sweep
ferro.succeed(boss("/repos/ferro/r2/issues", '{"title":"no hook"}', "POST") + " | grep -q 201")
task = "select count(*) from runs where repo = 'ferro/r2' and issue = 3"
ferro.succeed(boss("/repos/ferro/r2/issues/3", '{"assignees":["dev"]}', "PATCH") + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} \"{task}\") = 1")
ferro.succeed(boss("/repos/ferro/r2/issues/3", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or it would start again
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")

# Bootstrap makes the deleted hook again, and the secret file it kept still fits it.
ferro.succeed("systemctl restart ferromancer-bootstrap")
[again] = hooks()
assert again["id"] != hook["id"] and again["config"]["url"] == hook["config"]["url"], again
assert ferro.succeed("cat /state/ferromancer-oauth/webhook-secret").strip() == secret
