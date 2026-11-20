# Recovery after the backend stops under live Runs (ticket 35): on startup every Run still starting or running is marked interrupted, its unit
# stopped and its Claim released, a Task Run's item gets one comment and is Runnable again, and a pool user is never reused under a live unit.
up()
operator()
interrupted = lambda r: f"{psql} \"select state || ':' || (ended_at is not null) || ':' || exit_reason from runs where id = {r}\" | grep -qx 'interrupted:true:interrupted: Ferromancer stopped while it ran'"
unit_gone = lambda r: ferro.fail(f"systemctl is-active ferro-run-{r}.service")
dev_says = lambda: [c["body"].split(":")[0] for c in json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/quiet/issues/1/comments")) if c["user"]["login"] == "dev"]

# A restart mid-Task-Run. `quiet`'s issue stays open, which is what lets the next Run start. The Run is interrupted, its item gets exactly one
# comment (from its Agent, so no change by someone else), no progress mark is left, and a new Run starts on the item with the one Claim of a live Run.
ferro.succeed("touch /run/hold")
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"quiet","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/quiet/issues", '{"title":"slow","assignees":["dev"]}') + " | grep -q 201")
running = lambda after: f"test $({psql} \"select count(*) from runs where repo = 'ferro/quiet' and id > {after} and state = 'running'\") = 1"
ferro.wait_until_succeeds(running(0))
run1 = sql("select id from runs where repo = 'ferro/quiet'")
ferro.wait_until_succeeds("curl -sf -u op:hunter2hunter2 " + gitea + "/repos/ferro/quiet/issues/1/comments | grep -q 'looked at it'")  # the Run is at work
assert sql("select repo || issue from claims") == "ferro/quiet1"
ferro.systemctl("restart ferromancer")
ferro.wait_until_succeeds(interrupted(run1))
unit_gone(run1)
ferro.wait_until_succeeds(running(run1))
assert sql("select count(*) from claims c where not exists (select 1 from runs r where r.repo = c.repo and r.issue = c.issue and r.state in ('starting', 'running'))") == "0"  # none stale
assert sql("select count(*) from progress_marks") == "0"
ferro.wait_until_succeeds("test $(curl -sf -u op:hunter2hunter2 " + gitea + "/repos/ferro/quiet/issues/1/comments | grep -o 'looked at it' | wc -l) = 2")
assert dev_says() == ["Run started", "looked at it", "Run interrupted", "Run started", "looked at it"], dev_says()
comments = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/quiet/issues/1/comments"))
assert f"Run interrupted: [run {run1}]({ui}/runs/{run1})" in comments[2]["body"], comments[2]
ferro.succeed(boss("/repos/ferro/quiet/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or it would start again
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")

# The backend killed (SIGKILL takes its sudo and ferro-run with it, and no trap runs) under a Run whose Pi does not notice that its stdin closed
# (here stopped): the unit is an orphan until the new backend starts, which stops it before anything else. Its pool user's next Run starts in an empty Workspace.
ferro.succeed("touch /run/hold")
run2 = ferro.succeed(start("dev")).strip()
user2 = sql(f"select workspace_user from runs where id = {run2}")
ferro.wait_until_succeeds(f"test -e /state/workspaces/{user2}/home/who")
ferro.succeed(f"pkill -STOP -u {user2} fake-pi")
ferro.succeed("systemctl kill -s KILL ferromancer")
ferro.succeed(f"systemctl is-active ferro-run-{run2}.service && pgrep -u {user2} fake-pi")  # orphaned
ferro.wait_until_succeeds(interrupted(run2))
unit_gone(run2)
ferro.fail(f"pgrep -u {user2}")
ferro.fail("systemctl list-units --plain --no-legend 'ferro-run-*' | grep -q .")
ferro.succeed("rm /run/hold")
helper = ferro.succeed("sudo -u ferromancer sudo -n -l | grep -o '/nix/store/[^ ]*ferro-run$'").strip()
sudo = f"sudo -u ferromancer sudo -n {helper}"
ferro.succeed(f"test -e /state/workspaces/{user2}/home/who")  # what the Run left, until its user's next Run
ferro.succeed(sudo + f" start 98 {user2} dev -- sh -c 'test -z \"$(ls -A \"$HOME\")\"'")

# `ferro-run start` itself stops any unit of its pool user before it wipes, and no one else's.
ferro.succeed("systemd-run --quiet --collect --unit=ferro-run-97 -p User=pool1 sleep 1000")
ferro.succeed("systemd-run --quiet --collect --unit=ferro-run-96 -p User=pool2 sleep 1000")
ferro.succeed(sudo + " start 98 pool1 dev -- true")
unit_gone(97)
ferro.fail("pgrep -u pool1")
ferro.succeed("systemctl is-active ferro-run-96.service")
ferro.succeed("systemctl stop ferro-run-96.service")

# A Chat Run waiting on a question, interrupted by a restart: no comment (it has no item), the question is no longer offered or answerable,
# its Conversation's directory is the backend's again, and the next message resumes the Conversation in a new Run.
cid = chat_post("/api/conversations", {"agent": "boss"})[1]["id"]
status, m = chat_post(f"/api/conversations/{cid}/messages", {"text": "ask text What is your name?"})
chat1 = m["run"]
questions = f"curl -sf -b /tmp/op2 {ui}/api/conversations/{cid}/questions"
ferro.wait_until_succeeds(f"test $({questions} | grep -o '\"kind\"' | wc -l) = 1")
ferro.systemctl("restart ferromancer")
ferro.wait_until_succeeds(interrupted(chat1))
unit_gone(chat1)
ferro.wait_until_succeeds(f"test \"$({questions})\" = '[]'")
assert sql(f"select repo is null and conversation = {cid} from runs where id = {chat1}") == "t"
qid = sql(f"select id from questions where run = {chat1}")
assert chat_post(f"/api/conversations/{cid}/questions/{qid}/answer", {"value": "Ada"})[0] == 409
assert ferro.succeed(f"stat -c %U /state/ferromancer/conversations/{cid}").strip() == "ferromancer"
status, m = ask(cid, "$ echo lines=$(wc -l < /conversation/session.jsonl)")
assert status == 202 and m["run"] != chat1 and tool_out(m["run"])[-1] == "lines=2\n", (status, m)
ferro.succeed(f"systemctl stop ferro-run-{m['run']}.service")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
assert sql("select count(*) from claims") == "0"
