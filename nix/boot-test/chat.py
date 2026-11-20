up()
operator()
# Chat: only a chatable Agent (boss; dev is not) takes a Conversation. Its Chat Run resumes the Conversation's Pi session file,
# which lives on the state volume and is the pool user's only while the Run lasts. The fake Pi (given `--session`) appends each
# prompt to it and runs a message starting with "$ " as a shell command, so the Run's output shows the session and the Workspace.
# A message is answered with the Run's id at once (202); `ask` then waits until Pi has settled that message and reads the reply from the Run's file.
assert chat_post("/api/conversations", {"agent": "dev"})[0] == 422
assert chat_post("/api/conversations", {"agent": "nobody"})[0] == 404
assert chat_post("/api/conversations/1/messages", {"text": "x"})[0] == 404
ferro.succeed(f"{psql} 'select count(*) from conversations' | grep -qx 0")
ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' -H 'Content-Type: application/json' {ui}/api/conversations -d '{{\"agent\":\"boss\"}}') = 403")  # no Origin: CSRF
status, conv = chat_post("/api/conversations", {"agent": "boss"})
cid = conv["id"]
assert status == 201 and conv == {"id": cid, "agent": "boss"}, conv
cdir = f"/state/ferromancer/conversations/{cid}"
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
ferro.succeed(f"test -e /state/workspaces/{u4}/home/leftover")
ferro.succeed(f"(curl -sN -m 120 -b /tmp/op2 {ui}/api/runs/{r4}/events > /tmp/sse-idle &)")
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where id = {r4}\" | grep -qx 'succeeded:settled'")
ferro.succeed(f"test \"$(systemctl show -p LoadState --value ferro-run-{r4}.service)\" = not-found")
ferro.succeed(f"test ! -e /state/workspaces/{u4}")
ferro.succeed(f"{psql} \"select ended_at - started_at >= interval '30 seconds' from runs where id = {r4}\" | grep -qx t")
ferro.wait_until_succeeds("grep -q 'event: end' /tmp/sse-idle")
ferro.succeed("grep -q '^:' /tmp/sse-idle")
status, m = ask(cid4, "$ echo lines=$(wc -l < /conversation/session.jsonl) prior=$(grep -c 'rememb[e]red' /conversation/session.jsonl) $([ -e ~/leftover ] && echo leftover || echo clean)")
assert status == 202 and m["run"] != r4, m
assert tool_out(m["run"])[-1] == "lines=2 prior=1 clean\n", tool_out(m["run"])
ferro.succeed(f"systemctl stop ferro-run-{m['run']}.service")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
