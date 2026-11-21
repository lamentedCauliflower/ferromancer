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
gitea_cmd = r"""h="Authorization: token $GITEA_TOKEN"; curl -s -H "$h" http://127.0.0.1:3000/api/v1/user | grep -o '"login":"[a-z]*"'; curl -s -o /dev/null -w "repo=%{http_code}" -H "$h" -H "Content-Type: application/json" http://127.0.0.1:3000/api/v1/orgs/ferro/repos -d '{"name":"chatrepo"}'"""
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
ferro.wait_until_succeeds(f"test $(grep -c agent_settled /state/ferromancer/runs/{r3}.jsonl) -ge 2")  # both messages settled: the last delta has the whole text, but its message_end comes after it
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

# Chat Memory (ticket 57). One file per chatable Agent on the state volume, the backend's alone. A Chat Run's `memory` tool (the fake Pi's
# `memory <text>` message) sends the new content to the backend over Pi's RPC, which validates and saves it; the next Chat Run is handed
# the file, and its Pi sees it appended to its APPEND_SYSTEM.md, after the Agent's own text. Over about 16 KB the tool errors and the file stays.
mem = "/state/ferromancer/memory/boss.md"
append = "$ cat $PI_CODING_AGENT_DIR/APPEND_SYSTEM.md"
ferro.fail(f"test -e {mem}")
ferro.succeed("test \"$(stat -c '%U %a' /state/ferromancer/memory)\" = 'ferromancer 700'")
cm1 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
status, m1 = ask(cm1, append)
assert status == 202 and "# Chat Memory" not in tool_out(m1["run"])[-1], tool_out(m1["run"])
status, m = ask(cm1, "memory Prefers tabs.")
assert status == 202 and m["run"] == m1["run"] and tool_out(m1["run"])[-1] == "Memory saved.", tool_out(m1["run"])
assert ferro.succeed(f"cat {mem}") == "Prefers tabs." and ferro.succeed(f"stat -c %U {mem}").strip() == "ferromancer"
# That Run's prompt was fixed at its start. A new Conversation (so a new Run) gets the memory, under a heading after the Agent's own prompt.
cm2 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
status, m2 = ask(cm2, append)
prompt = tool_out(m2["run"])[-1]
assert m2["run"] != m1["run"] and prompt.count("\n\n# Chat Memory\n\n") == 1 and prompt.endswith("Prefers tabs."), prompt
assert prompt.startswith(tool_out(m1["run"])[0]), prompt  # the Agent's own prompt as it was, then the memory
# No pool user reads the file or its directory, from outside a Run or in one.
for u in ["pool1", "pool2"]:
    ferro.fail(f"sudo -u {u} cat {mem}")
status, m3 = ask(cm2, "$ cat /state/ferromancer/memory/boss.md 2>&1")
assert "Permission denied" in tool_out(m3["run"])[-1], tool_out(m3["run"])
# The cap: exactly 16384 bytes is saved; one more is a tool error saying so, and the file is as it was. The last write wins.
assert tool_out(ask(cm2, "memory " + "y" * 16384)[1]["run"])[-1] == "Memory saved." and ferro.succeed(f"wc -c < {mem}").strip() == "16384"
err = tool_out(ask(cm2, "memory " + "z" * 16385)[1]["run"])[-1]
assert "limited to 16384 bytes" in err and "is 16385 bytes" in err and "Nothing was saved" in err, err
assert ferro.succeed(f"cat {mem}") == "y" * 16384
ask(cm2, "memory Prefers spaces.")
assert ferro.succeed(f"cat {mem}") == "Prefers spaces."
for r in (m1["run"], m2["run"]):
    ferro.succeed(f"systemctl stop ferro-run-{r}.service")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
# Task Runs have neither: a Task Run of the same Agent (held while its Pi's command line is read) has no extension, and the prompt it prints has no memory.
ferro.succeed("touch /run/hold")
tr = int(ferro.succeed(start("boss")))
ferro.wait_until_succeeds(f"{psql} \"select workspace_user from runs where id = {tr} and state = 'running'\" | grep -q pool")
ut = ferro.succeed(f"{psql} \"select workspace_user from runs where id = {tr}\"").strip()
ferro.wait_until_succeeds(f"pgrep -u {ut} fake-pi")
assert " -e " not in argv(ut), argv(ut)
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {tr}\" | grep -qx succeeded")
task_out = "".join(tool_out(tr))
assert "dir=/run/" in task_out and "Chat Memory" not in task_out and "Prefers spaces." not in task_out, task_out

# The Operator's editor (ticket 58): the same file over the API, behind the session and the same-origin proof (as every state change), with
# the cap enforced here too. Each write records who made it: the Conversation whose Chat Run's `memory` tool wrote it, or the Operator's login.
# The last write above was the tool's, in cm2.
def mem_api(body=None):
    cmd = f"curl -s -b /tmp/op2 -H 'Origin: {ui}' -H 'Content-Type: application/json' -w '\\n%{{http_code}}'"
    if body is not None:
        cmd += f" -X PUT -d {shlex.quote(json.dumps(body))}"
    out = ferro.succeed(f"{cmd} {ui}/api/agents/boss/memory")
    text, status = out.rsplit("\n", 1)
    return int(status), (json.loads(text) if text.startswith("{") else text)

status, api = mem_api()
assert status == 200 and api["content"] == "Prefers spaces." and api["max_bytes"] == 16384, api
assert api["last_change"]["conversation"] == cm2 and api["last_change"]["actor"] is None and api["last_change"]["at"] > 0, api
assert ferro.succeed(f"curl -s -o /dev/null -w '%{{http_code}}' {ui}/api/agents/boss/memory").strip() == "401"  # no session
assert code("/tmp/op2", ui + "/api/agents/dev/memory").startswith("422")  # not chatable: no Chat Memory
assert code("/tmp/op2", ui + "/api/agents/nobody/memory").startswith("404")
put = f"curl -s -X PUT -H 'Content-Type: application/json' -o /dev/null -w '%{{http_code}}' {ui}/api/agents/boss/memory -d '{{\"content\":\"x\"}}'"
assert ferro.succeed(f"{put} -H 'Origin: {ui}'").strip() == "401"  # no session
assert ferro.succeed(f"{put} -b /tmp/op2").strip() == "403"  # a session, but no same-origin proof
assert ferro.succeed(f"{put} -b /tmp/op2 -H 'Origin: http://evil.example'").strip() == "403"
assert ferro.succeed(f"cat {mem}") == "Prefers spaces."
# The cap, server-side: one byte over is a 413 with the tool's own message and nothing is written; exactly the cap is saved.
status, err = mem_api({"content": "z" * 16385})
assert status == 413 and "limited to 16384 bytes" in err and "is 16385 bytes" in err and "Nothing was saved" in err, (status, err)
assert ferro.succeed(f"cat {mem}") == "Prefers spaces."
assert mem_api({"content": "y" * 16384})[0] == 204 and ferro.succeed(f"wc -c < {mem}").strip() == "16384"
# The Operator's own edit is recorded as theirs, and the next Chat Run (a new Conversation, so a new Run) is handed it.
edited = "Remembers: the Operator prefers tabs."
assert mem_api({"content": edited})[0] == 204 and ferro.succeed(f"cat {mem}") == edited
status, api = mem_api()
assert status == 200 and api["content"] == edited and api["last_change"]["conversation"] is None and api["last_change"]["actor"] == "op", api
cm3 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
status, m = ask(cm3, append)
prompt = tool_out(m["run"])[-1]
assert status == 202 and prompt.count("\n\n# Chat Memory\n\n") == 1 and prompt.endswith(edited), prompt
# A change by the tool again records the Conversation it came from, which the API reports, and the Conversation's transcript has it.
status, m = ask(cm3, "memory The Operator's memory, edited by the agent.")
assert status == 202 and tool_out(m["run"])[-1] == "Memory saved.", tool_out(m["run"])
api = mem_api()[1]
assert api["content"] == "The Operator's memory, edited by the agent." and api["last_change"]["conversation"] == cm3 and api["last_change"]["actor"] is None, api
# The change is in the Run's transcript, which is what the Conversation's stream shows (the fake Pi writes no `message` lines of its own, so a
# finished Conversation's history from the session file holds only the operator's messages; a real Pi writes the tool call there too).
trun = json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 {ui}/api/runs/{m['run']}"))
memcalls = [i for i in trun["transcript"] if i["type"] == "tool_call" and i["name"] == "memory"]
assert [(c["args"], c["result"], c["is_error"]) for c in memcalls] == [({"content": "The Operator's memory, edited by the agent."}, "Memory saved.", False)], memcalls
ferro.succeed(f"systemctl stop ferro-run-{m['run']}.service")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")

# The Conversation list and history (ticket 54). Each Conversation has a title (its first message) and last activity, and the list is newest
# first. While a Chat Run is live its session file is that Run's user's (ticket 51), so the history is the copy the backend took when the Run
# started (ticket 108) and the Run is named as well; once it ends the directory is the backend's again and the file is the history. Continuing an
# older Conversation starts a new Chat Run on the same session, which still has what was said before.
convs = lambda: json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 {ui}/api/conversations"))
detail = lambda c: json.loads(ferro.succeed(f"curl -sf -b /tmp/op2 {ui}/api/conversations/{c}"))
older = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
m_old = ask(older, "the older words")[1]
newer = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
m_new = ask(newer, "the newer words")[1]
empty = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
listed = convs()
assert [c["id"] for c in listed[:3]] == [empty, newer, older], listed[:3]
assert (listed[1]["agent"], listed[1]["title"], listed[2]["title"]) == ("boss", "the newer words", "the older words"), listed[:3]
assert listed[1]["updated_at"] >= listed[2]["updated_at"] and listed[0]["title"] is None, listed[:3]
live = detail(older)  # a new Conversation: nothing came before this Run, so there is no earlier history to show
assert (live["run"], live["history"]) == (m_old["run"], []), live
assert ferro.succeed(f"curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' {ui}/api/conversations/999999") == "404"
for r in (m_old["run"], m_new["run"]):
    ferro.succeed(f"systemctl stop ferro-run-{r}.service")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
cdir = f"/state/ferromancer/conversations/{older}"
ferro.wait_until_succeeds(f"test $(stat -c %U {cdir}) = ferromancer")
earlier = [{"type": "message", "role": "user", "text": "the older words"}]
assert (detail(older)["run"], detail(older)["history"]) == (None, earlier), detail(older)
assert detail(newer)["history"] == [{"type": "message", "role": "user", "text": "the newer words"}], detail(newer)
assert detail(empty)["history"] == [], detail(empty)
# Continuing the older one: a new Chat Run, which resumes its session, so the fake Pi's command reads the earlier message from it.
status, m_again = ask(older, "$ head -1 /conversation/session.jsonl")
assert status == 202 and m_again["run"] not in (m_old["run"], m_new["run"]), m_again
assert json.loads(tool_out(m_again["run"])[-1]) == {"type": "message", "role": "user", "content": "the older words"}, tool_out(m_again["run"])
# Opened mid-Run, the Conversation shows the turn from before this Run, from the copy the backend made of the session file when the Run
# started, beside the live Run whose stream replays what came after that copy: no turn is in both.
mid = detail(older)
assert (mid["run"], mid["history"]) == (m_again["run"], earlier), mid
ferro.succeed(f"systemctl stop ferro-run-{m_again['run']}.service")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
ferro.wait_until_succeeds(f"test $(stat -c %U {cdir}) = ferromancer")
assert [i["text"] for i in detail(older)["history"]] == ["the older words", "$ head -1 /conversation/session.jsonl"], detail(older)
