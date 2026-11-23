import re

up()
operator()
# ask_operator. A Chat Run's Pi is started with the extension (`-e`; Task Runs are not), and the fake Pi, given a message
# `ask <choice|text|confirm> <question>[ | <option>]...`, raises Pi's extension UI request and blocks until the response arrives.
# The question is stored and offered by the API with its options (and is an item in the Run's events), the answer goes back to
# Pi, which then goes on; a question nobody answers does not keep the Run past its idle timeout.
cid = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]  # another Conversation, which has no such question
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
assert re.search(r" -e /nix/store/[a-z0-9]+-ask-operator -e /nix/store/[a-z0-9]+-memory$", argv(u5).strip()) and "--session /conversation/session.jsonl" in argv(u5), argv(u5)
assert not [e for e in run_events(r5) if e["type"] == "agent_settled"]  # Pi is blocked on the question
ferro.succeed(f"{psql} \"select state from runs where id = {r5}\" | grep -qx running")
# The Run's events as the SSE endpoint streams them. Whole lines only: `curl -m 3` cuts the line it is on when its timeout comes, so a last one
# without its newline is not an event yet (`run_events`' rule in prelude.py).
def events():
    out = ferro.succeed(f"curl -sN -m 3 -b /tmp/op2 {ui}/api/runs/{r5}/events || true")
    return [json.loads(l[5:]) for l in out.split("\n")[:-1] if l.startswith("data: {")]
assert [e["item"] for e in events() if e["item"]["type"] == "question"] == [{"type": "question", "id": q["id"], "kind": "choice", "title": "Which colour?", "options": ["red", "blue"], "answer": None}]
ans = lambda body, qid=q["id"], c=cid5: chat_post(f"/api/conversations/{c}/questions/{qid}/answer", body)
ferro.succeed(f"test $(curl -s -b /tmp/op2 -o /dev/null -w '%{{http_code}}' -H 'Content-Type: application/json' {ui}/api/conversations/{cid5}/questions/{q['id']}/answer -d '{{\"value\":\"red\"}}') = 403")  # no Origin: CSRF
assert ans({"value": "red"}, "nope")[0] == 404 and ans({"value": "red"}, c=cid)[0] == 404, "not this question's"
assert [ans(b)[0] for b in [{"value": "green"}, {"confirmed": True}, {}, {"value": "red", "cancelled": True}]] == [422] * 4  # not an answer to a choice
assert questions() == [q]  # none of them took it
assert ans({"value": "blue"}) == (204, "")
assert ans({"value": "red"})[0] == 409  # answered already
wait_line(r5, "agent_settled")
assert tool_out(r5) == ["blue"], tool_out(r5)  # what Pi's tool returned to the Agent
assert [e for e in run_events(r5) if e["type"] == "extension_ui_response"] == [{"type": "extension_ui_response", "id": q["id"], "value": "blue"}]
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
wait_line(r5, "agent_settled", 2, exact=True)  # exactly: a third would be the Pi going on without a message
assert tool_out(r5)[-1] == "no", tool_out(r5)
assert chat_post(f"/api/conversations/{cid5}/messages", {"text": "ask text What is your name?"}) == (202, {"run": r5})
pending(1)
[q3] = questions()
assert (q3["kind"], q3["options"]) == ("text", []), q3
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where id = {r5}\" | grep -qx 'succeeded:idle: a question was never answered'")
ferro.succeed(f"{psql} \"select r.ended_at - q.asked_at >= interval '30 seconds' from runs r join questions q on q.run = r.id where r.id = {r5} and q.id = '{q3['id']}'\" | grep -qx t")
ferro.succeed(f"test \"$(systemctl show -p LoadState --value ferro-run-{r5}.service)\" = not-found")
ferro.succeed(f"test ! -e /state/workspaces/{u5}")
assert questions() == [] and ans({"value": "Ada"}, q3["id"])[0] == 409  # its Run is over: nobody is left to hear it
assert ans({"value": "x"}, q3["id"], 99999)[0] == 404

# A Pi that ignores the abort. The idle timeout aborts the turn of a question nobody answers (30 s), and Pi then gets a bounded
# grace period (5 s here, FERRO_ABORT_GRACE_SECS in nix/boot-test.nix; 30 s is the backend's default) to settle; this one never
# does, so the Run is failed, its unit stopped, its Workspace wiped and released.
cid6 = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
status, m = chat_post(f"/api/conversations/{cid6}/messages", {"text": "deaf ask text Anyone there?"})
r6 = m["run"]
assert status == 202
ferro.wait_until_succeeds(f"test $(curl -sf -b /tmp/op2 {ui}/api/conversations/{cid6}/questions | grep -o '\"kind\"' | wc -l) = 1")
u6 = ferro.succeed(f"{psql} \"select workspace_user from runs where id = {r6}\"").strip()
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where id = {r6}\" | grep -qx 'failed:abort timed out'")
# All three parts of that wait are spent before the failure: the question's idle timeout (30 s, chatIdleSeconds), the abort grace (5 s,
# FERRO_ABORT_GRACE_SECS), then the unit's stop and the Workspace's wipe (the 10 s of room in the bound, under a full suite's load). A 30 s grace
# would end it at 60 s plus that stop and wipe, so the 55 s upper bound still catches a grace this setting did not shorten.
ferro.succeed(f"{psql} \"select r.ended_at - q.asked_at >= interval '35 seconds' and r.ended_at - q.asked_at < interval '55 seconds' from runs r join questions q on q.run = r.id where r.id = {r6}\" | grep -qx t")
ferro.succeed(f"test \"$(systemctl show -p LoadState --value ferro-run-{r6}.service)\" = not-found")
ferro.succeed(f"test ! -e /state/workspaces/{u6}")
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
wait_line(busy_run, "agent_settled")
assert tool_out(busy_run)[-1] == "busy\n", tool_out(busy_run)
ferro.wait_until_succeeds(ended(busy_run))
ferro.succeed(early(busy_run, 37))  # its turn (15 s), then the 30 s idle timeout, would take 45 s; no abort grace is in it (only a Pi that ignores an abort gets one)
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/r7'\") = 2")
for n in [1, 2]:
    ferro.succeed(bot("boss", f"/repos/ferro/r7/issues/{n}", '{"state":"closed"}') + " -X PATCH | grep -q 201")  # or they would start again
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
