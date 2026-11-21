up()
tokens_before, held_before = tokens(), held()
# The UI needs a session from the Gitea login, and only Gitea admins get one. Browsers (curl here) use the pinned URL's host.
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
for path in ["/", "/runs/123", "/assets/x.js"]:
    assert code("/tmp/anon", ui + path) == f"303 {ui}/auth/login", path
for path in ["/api/me", "/api/runs"]:
    assert code("/tmp/anon", ui + path).startswith("401"), path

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

# Runs to list. Two the test starts by hand and kills (the first, `manual_id`, has no trigger, repo or issue), and two the
# sweep starts for assigned issues: r2's (whose fake Pi comments on issue 2 and closes it) and r3's.
ferro.succeed("touch /run/hold")  # keeps a Run alive until it is killed
failed = []
for agent in ["dev", "rev"]:
    failed.append(int(ferro.succeed(start(agent))))
    ferro.wait_until_succeeds("pkill -KILL fake-pi")
    ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {failed[-1]}\" | grep -qx failed")
ferro.succeed("rm /run/hold")
manual_id = failed[0]
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r2","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
for t in ["unused", "build it"]:
    ferro.succeed(boss("/repos/ferro/r2/issues", f'{{"title":"{t}"}}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/r2/issues/2", '{"assignees":["dev"]}', "PATCH") + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/r2' and issue = 2 and state = 'succeeded'\") = 1")
rid = sql("select id from runs where repo = 'ferro/r2'")
session = ferro.succeed(f"cat /state/ferromancer/runs/{rid}.jsonl")
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r3","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/r3/issues", '{"title":"another"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/r3/issues/1", '{"assignees":["dev"]}', "PATCH") + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/r3'\") -ge 1")
ferro.succeed(boss("/repos/ferro/r3/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or it would start again
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
rid3 = sql("select id from runs where repo = 'ferro/r3'")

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
assert (manual["id"], manual["trigger"], manual["repo"], manual["issue"]) == (manual_id, None, None, None), manual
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
manual = run_json(manual_id)  # killed mid-Run: no usage was reported, the transcript is whatever was written
assert (manual["trigger"], manual["item_url"], manual["state"]) == (None, None, "failed"), manual
assert sql(f"select tokens from runs where id = {manual_id}") == str(manual["tokens"])  # a killed Run's row keeps what it had reported
# An expired transcript (its session file is gone) is a notice, not an error; the metadata stays.
assert run_json(rid3)["transcript"] and run_json(rid3)["tokens"]
ferro.succeed(f"rm /state/ferromancer/runs/{rid3}.jsonl")
d = run_json(rid3)
assert (d["transcript"], d["transcript_expired"], d["tokens"], d["cost"], d["state"]) == (None, True, None, None, "succeeded"), d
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
ferro.wait_until_succeeds("grep -q -e '-e /run/hold' /tmp/sse.out")  # the fake Pi has reached the hold (an earlier step's script mentions /run/hold in a comment: not that)
assert ferro.succeed(f"{psql} \"select state from runs where id = {live}\"").strip() == "running"
got = sse(ferro.succeed("cat /tmp/sse.out"))
assert got and all(e["event"] == "item" for e in got), got  # events arrived while running; no end yet
ids = [int(e["id"]) for e in got]
assert ids == sorted(set(ids)), ids
mid = ids[len(ids) // 2]
ferro.wait_until_succeeds(f"{stream % live} --max-time 5 -H 'Last-Event-ID: {mid}' > /tmp/again.out || true; grep -q '^id: {ids[-1]}$' /tmp/again.out")  # until the stream has delivered the last event; the Run is held, so there is no more
again = sse(ferro.succeed("cat /tmp/again.out"))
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

# Retention (ticket 36): a Run that ended more than runRetentionDays (default 30) ago loses its session file; the row stays and the API says expired.
# A Run that ended just inside the period, and a live one (however old its start), keep theirs. Triggered over the ctl socket (it also runs hourly).
retention = lambda: ferro.succeed("sudo -u ferromancer curl -sf --unix-socket /run/ferromancer/ctl.sock -X POST http://x/retention")
ferro.succeed("touch /run/hold")
old_live = int(ferro.succeed(start("dev")))
ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {old_live}\" | grep -qx running")
sql(f"update runs set started_at = now() - interval '60 days' where id = {old_live}")
sql(f"update runs set ended_at = now() - interval '31 days' where id = {rid}")
sql(f"update runs set ended_at = now() - interval '29 days' where id = {manual_id}")
f = lambda i: f"/state/ferromancer/runs/{i}.jsonl"
assert retention().strip() == "1"  # only rid's; every other Run ended recently or is live
ferro.fail(f"test -e {f(rid)}")
for kept in [manual_id, live, old_live]:
    ferro.succeed(f"test -e {f(kept)}")
d = run_json(rid)
assert (d["transcript"], d["transcript_expired"], d["retention_days"], d["state"], d["trigger"], d["repo"]) == (None, True, 30, "succeeded", "issue", "ferro/r2"), d
assert sql(f"select count(*) from runs where id = {rid}") == "1"
assert run_json(manual_id)["transcript_expired"] is False and run_json(live)["transcript_expired"] is False
# The stream of an expired Run ends cleanly, with no item and no error.
assert sse(ferro.succeed(f"{stream % rid} --max-time 20")) == [{"event": "end", "data": "succeeded"}]
assert retention().strip() == "0"
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {old_live}\" | grep -qx succeeded")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")

# The daily cost cap: `capped` may spend 0.0005 USD a UTC day and the fake Pi's first message costs 0.001, so its Run
# (held: it would stay alive) is stopped with the reason and the Agent is paused until the next UTC midnight, which
# keeps its assigned issue from getting a Run. The pause lifts when its time has passed, with nothing to run for it.
ferro.succeed("touch /run/hold")
ferro.succeed(start("capped"))
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where agent = 'capped'\" | grep -qx 'failed:cost cap'")
ferro.succeed(f"{psql} \"select cost >= 0.001 - 1e-9 and tokens >= 15 from runs where agent = 'capped'\" | grep -qx t")  # recorded on the Run
ferro.wait_until_fails("pgrep fake-pi")  # its unit is gone
ferro.succeed(f"{psql} \"select paused_until = (date_trunc('day', now() at time zone 'utc') + interval '1 day') at time zone 'utc' from agents_state where agent = 'capped'\" | grep -qx t")
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r1","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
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

# Sub-agent spend counts toward the cap (ticket 95): `spender` may spend 0.005 USD a UTC day. Its fake Pi (prompt `subagent`) makes one `subagent`
# call, whose result is a real Pi's, reporting 0.03 USD of child usage; its own message costs 0.001, so only the sub-agent spend crosses the cap.
ferro.succeed("sudo -u ferromancer curl -sf " + sock + " -d '{\"agent\":\"spender\",\"prompt\":\"subagent\"}'")
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where agent = 'spender'\" | grep -qx 'failed:cost cap'")
ferro.succeed(f"{psql} \"select tokens = 60 and abs(cost - 0.031) < 1e-9 from runs where agent = 'spender'\" | grep -qx t")  # its own message and the children's, on the Run
ferro.succeed(f"{psql} \"select paused_until > now() from agents_state where agent = 'spender'\" | grep -qx t")
ferro.wait_until_fails("pgrep fake-pi")

# The Agent page: the Operator's API lists every declared Agent; an unhealthy one carries its reason; the capped one's
# spend, pause and recent Runs equal what the tables hold (queried here, not through the API).
assert sorted(a["name"] for a in get("")) == sorted(["boss", "dev", "rev", "rev2", "plan", "squat", "ghoul", "capped", "spender", "timer", "nokey", "badmodel"])
nokey = get("/nokey")
assert (nokey["healthy"], nokey["reason"], nokey["role"], nokey["reports_to"], nokey["model"]) == (False, "the API key file of provider gone is missing or empty", "implementer", "boss", "gone/m"), nokey
boss_agent = get("/boss")
assert (boss_agent["healthy"], boss_agent["reason"], boss_agent["chatable"], boss_agent["reports_to"], boss_agent["description"], boss_agent["paused"], boss_agent["limits"]) == (True, None, True, None, "owns", False, {"daily_cost_cap": 10, "run_timeout": 7200, "max_concurrent_runs": None}), boss_agent
capped = get("/capped")
today = float(ferro.succeed(f"{psql} \"select coalesce(sum(cost), 0) from runs where agent = 'capped' and started_at >= date_trunc('day', now() at time zone 'utc') at time zone 'utc'\""))
until = ferro.succeed(f"{psql} \"select to_char(paused_until at time zone 'UTC', 'YYYY-MM-DD HH24:MI:SS') from agents_state where agent = 'capped'\"").strip()
assert today >= 0.001 and abs(capped["spent_today"] - today) < 1e-9, (capped["spent_today"], today)
assert capped["paused"] and capped["paused_until"].replace("T", " ").rstrip("Z") == until and capped["limits"] == {"daily_cost_cap": 0.0005, "run_timeout": 7200, "max_concurrent_runs": None}, capped
assert [r["id"] for r in capped["runs"]] == [int(i) for i in ferro.succeed(f"{psql} \"select id from runs where agent = 'capped' order by id desc limit 10\"").split()] and capped["runs"], capped
ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' {ui}/api/agents/nobody) = 404")
assert code("/tmp/anon", ui + "/api/agents").startswith("401") and code("/tmp/anon", ui + "/api/agents/capped").startswith("401")

# Unpause (ticket 44): `spender` is paused by 0.031 USD of spend against a cap of 0.005. The POST needs the session and the CSRF proof; an Agent that is not paused is a 409.
unpause = lambda name, hdr=f"-b /tmp/op2 -H 'Origin: {ui}'": ferro.succeed(f"curl -s {hdr} -X POST -o /dev/null -w '%{{http_code}}' {ui}/api/agents/{name}/unpause").strip()
assert unpause("spender", f"-H 'Origin: {ui}'") == "401"  # no session
assert unpause("spender", "-b /tmp/op2") == "403"  # a session, but no Origin
assert unpause("spender", "-b /tmp/op2 -H 'Origin: http://evil.example'") == "403"
assert unpause("spender", "-b /tmp/op2 -H 'Sec-Fetch-Site: cross-site'") == "403"
assert code("/tmp/op2", f"{ui}/api/agents/spender/unpause").startswith("405")  # not a GET
assert unpause("nobody") == "404" and unpause("boss") == "409"  # unknown; not paused
assert sql("select count(*) from agent_actions") == "0" and get("/spender")["paused"]  # none of it did anything
ferro.succeed(bot("boss", "/repos/ferro/r1/issues", '{"title":"for the unpaused","assignees":["spender"]}') + " | grep -q 201")
spender_runs = "select count(*) from runs where agent = 'spender' and repo = 'ferro/r1'"
ferro.sleep(6)  # three sweeps: paused, so no Run
assert sql(spender_runs) == "0"
assert unpause("spender") == "204"
# The next sweep starts the Run. Every message of the fake Pi costs 0.001 USD: the old 0.031 USD does not pause the Agent again at the first one (as it would
# if it counted), only the Run's own spend does, once it passes the 0.005 cap: at the sixth message, 0.006 USD.
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where agent = 'spender' and repo = 'ferro/r1'\" | grep -qx 'failed:cost cap'")
assert sql("select tokens = 90 and abs(cost - 0.006) < 1e-9 from runs where agent = 'spender' and repo = 'ferro/r1'") == "t"
assert sql("select paused_until > now() from agents_state where agent = 'spender'") == "t"
assert sql("select count(*) || '|' || min(actor) || '|' || min(action) || '|' || bool_and(at > now() - interval '5 minutes') || '|' || bool_and(spent_today > 0.03) from agent_actions where agent = 'spender'") == "1|op|unpause|true|true"
spender = get("/spender")
assert spender["paused"] and spender["spent_today"] > 0.036 and abs(spender["cap_spent"] - 0.006) < 1e-9 and spender["last_unpause"]["by"] == "op", spender
# Closing the item keeps it from being Runnable again. A second unpause is recorded too, and with the Agent no longer paused, a third is a 409.
n = sql("select issue from runs where agent = 'spender' and repo = 'ferro/r1'")
ferro.succeed(bot("boss", f"/repos/ferro/r1/issues/{n}", '{"state":"closed"}') + " -X PATCH | grep -q 201")
assert unpause("spender") == "204" and unpause("spender") == "409"
assert sql("select count(*) from agent_actions where agent = 'spender'") == "2" and abs(get("/spender")["cap_spent"]) < 1e-9
ferro.wait_until_succeeds("test $(" + psql + " 'select count(*) from runs where ended_at is null') = 0")

# Cancel a Run (ticket 42): the Operator's POST, behind the session and the CSRF layer, stops the unit, records `cancelled` and releases everything the normal way.
cancel = lambda i, hdr=f"-b /tmp/op2 -H 'Origin: {ui}'": ferro.succeed(f"curl -s -m 20 {hdr} -X POST -o /tmp/cancel.out -w '%{{http_code}} %{{time_total}}' {ui}/api/runs/{i}/cancel").split()
units = "systemctl list-units --plain --no-legend 'ferro-run-*' | grep -q ."
ferro.succeed("touch /run/hold")
# A Run started by hand (no item), cancelled twice at once: both are answered, one of them 200, and nothing of the Run is left.
mid = int(ferro.succeed(start("dev")))
ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {mid}\" | grep -qx running")
ferro.wait_until_succeeds(f"grep -q 'run/hold' /state/ferromancer/runs/{mid}.jsonl")
muser = sql(f"select workspace_user from runs where id = {mid}")
ferro.succeed(f"pgrep -u {muser} fake-pi")
both = f"curl -s -b /tmp/op2 -H 'Origin: {ui}' -X POST -o /dev/null -w '%{{http_code}}\\n' {ui}/api/runs/{mid}/cancel"
ferro.succeed(f"{both} > /tmp/both1 & {both} > /tmp/both2 & wait")
codes = sorted(ferro.succeed("cat /tmp/both1 /tmp/both2").split())
assert codes[0] == "200" and codes[1] in ("200", "409"), codes
assert sql(f"select state || ':' || exit_reason || ':' || (ended_at is not null) from runs where id = {mid}") == "cancelled:cancelled by the Operator:true"
ferro.fail(f"pgrep -u {muser}")
ferro.fail(units)

# A Task Run on an item, held by the fake Pi. Without a session, or with one and no same-origin proof, the request is refused and the Run goes on.
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"cx","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/cx/issues", '{"title":"stop me","assignees":["dev"]}') + " | grep -q 201")
cx = f"{psql} \"select count(*) from runs where repo = 'ferro/cx'\""
ferro.wait_until_succeeds(f"{psql} \"select state from runs where repo = 'ferro/cx'\" | grep -qx running")
cid = int(sql("select id from runs where repo = 'ferro/cx'"))
ferro.wait_until_succeeds(f"grep -q 'run/hold' /state/ferromancer/runs/{cid}.jsonl")
cuser = sql(f"select workspace_user from runs where id = {cid}")
assert sql("select repo || issue from claims") == "ferro/cx1"
assert cancel(cid, f"-H 'Origin: {ui}'")[0] == "401"  # no session
assert cancel(cid, "-b /tmp/op2")[0] == "403"  # a session, but no Origin
assert cancel(cid, "-b /tmp/op2 -H 'Origin: http://evil.example'")[0] == "403"
assert cancel(cid, "-b /tmp/op2 -H 'Sec-Fetch-Site: cross-site'")[0] == "403"
assert code("/tmp/op2", f"{ui}/api/runs/{cid}/cancel").startswith("405")  # not a GET
assert sql(f"select state from runs where id = {cid}") == "running"
ferro.succeed(f"pgrep -u {cuser} fake-pi")
assert cancel(99999999)[0] == "404"
# The Operator's own POST: answered once the Run is recorded as cancelled, within a few seconds.
status, took = cancel(cid)
assert status == "200" and float(took) < 10 and json.loads(ferro.succeed("cat /tmp/cancel.out")) == {"state": "cancelled"}, (status, took)
assert sql(f"select state || ':' || exit_reason || ':' || (ended_at is not null) from runs where id = {cid}") == "cancelled:cancelled by the Operator:true"
assert json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 {ui}/api/runs/{cid}"))["state"] == "cancelled"
ferro.fail(f"pgrep -u {cuser}")  # no process of the Run is left
ferro.fail(units)
# The Claim goes last, after the comment and the mark, so the comment is there once the Claim is gone; the Workspace is wiped and its user is free.
ferro.wait_until_succeeds("test $(" + psql + " 'select count(*) from claims') = 0")
ferro.wait_until_succeeds(f"test ! -e /state/workspaces/{cuser} && test ! -e /run/{cuser}")
started = lambda i, title: f"Run started: [run {i}]({ui}/runs/{i}) (issue for {title})"
cancelled = lambda i: f"Run {i} was cancelled by the Operator. [run {i}]({ui}/runs/{i})"
assert said("cx", 1, "dev") == [started(cid, "stop me"), cancelled(cid)], said("cx", 1, "dev")  # one cancel comment, from the Agent, and no "without a comment" one
# Cancelling again, a Run that is over, changes nothing.
assert cancel(cid)[0] == "409" and sql(f"select state from runs where id = {cid}") == "cancelled"
# The Operator meant stop: the item is still Runnable for dev (open, assigned, unblocked), but the cancelled Run left a mark, so over several sweeps nothing starts.
ferro.sleep(8)
assert sql("select count(*) from runs where repo = 'ferro/cx'") == "1" and sql("select count(*) from claims") == "0"
assert said("cx", 1, "dev") == [started(cid, "stop me"), cancelled(cid)]
# Until someone else changes the item: the Operator's comment starts exactly one more Run, which can be cancelled again, and is left alone again.
ferro.succeed(op + "/repos/ferro/cx/issues/1/comments -d '{\"body\":\"go on, then\"}' -o /dev/null")
ferro.wait_until_succeeds(f"test $({cx}) = 2")
cid2 = int(sql("select max(id) from runs where repo = 'ferro/cx'"))
ferro.wait_until_succeeds(f"grep -q 'run/hold' /state/ferromancer/runs/{cid2}.jsonl")  # the unit is up, and the fake Pi in its sleep
assert cancel(cid2)[0] == "200"
ferro.wait_until_succeeds("test $(" + psql + " 'select count(*) from claims') = 0")
ferro.sleep(8)
assert sql("select count(*) from runs where repo = 'ferro/cx'") == "2"
assert said("cx", 1, "dev") == [started(cid, "stop me"), cancelled(cid), started(cid2, "stop me"), cancelled(cid2)]
ferro.succeed(boss("/repos/ferro/cx/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")
ferro.succeed("rm /run/hold")

# The Escalation count (ticket 45): the open issues and pull requests assigned to the Operator, counted by Gitea's own search as the Operator
# (one request per type, not one per repo), for the UI's header. Nothing is assigned to them yet, so the count starts empty.
escalations = lambda: json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 {ui}/api/escalations"))
assert code("/tmp/anon", ui + "/api/escalations").startswith("401")
before = escalations()
assert before == {"issues": 0, "pulls": 0}, before
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"esc","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/esc/issues", '{"title":"an Issue for the Operator"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/esc/contents/f.txt", '{"content":"aGk=","message":"f","new_branch":"feat"}', "PUT") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/esc/pulls", '{"head":"feat","base":"main","title":"a pull request for the Operator"}') + " | grep -q 201")
assert escalations() == before, "assigned to nobody: neither item is an Escalation"
# The item and the pull request (#2), each assigned to the Operator alone. Gitea's issue indexer fills in behind the writes, so the count is waited for.
counted = lambda want: ferro.wait_until_succeeds(f"curl -sf -b /tmp/op2 {ui}/api/escalations | grep -qx '{json.dumps(want, separators=(',', ':'))}'")
for n in (1, 2):
    ferro.succeed(boss(f"/repos/ferro/esc/issues/{n}", '{"assignees":["op"]}', "PATCH") + " | grep -q 201")
counted({"issues": 1, "pulls": 1})
assert escalations() == {"issues": 1, "pulls": 1}  # one issue and one pull request: two items
# Closing one leaves one: only open items count.
ferro.succeed(boss("/repos/ferro/esc/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")
counted({"issues": 0, "pulls": 1})
assert escalations() == {"issues": 0, "pulls": 1}
