# The sweep starts a Task Run for an issue assigned to an Agent, once nothing open blocks it. Blocked by an open
# issue it waits; the closed blocker is still in Gitea's dependency list and must not matter. Also its claims, parking, unreadable repos,
# multiple assignees and the no-progress rule. The review flow is in the `review` and `rework-cap` checks.
up()
# The real JWT signing key path, the one check that still takes it (ticket 121; the others get a fixed key): the guest's preStart made it
# before Gitea looked, so a hard stop leaves no key or a whole one (ticket 109) rather than the zero-length file Gitea's own write leaves.
# Gitea refuses to start on a key it cannot parse, so its being up says this one loads.
key = "/state/gitea/data/jwt/private.pem"
ferro.succeed(f"head -c 27 {key} | grep -qx -- '-----BEGIN PRIVATE KEY-----'")
ferro.succeed(f"test $(wc -c < {key}) -gt 3000")  # a 4096-bit PKCS#8 key is ~3.2 kB (Gitea's own, unreached, makes a 2048-bit one)
unhealthy_ghoul()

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
assert len(by_dev) == 2, by_dev  # it commented itself (ticket 29): no comment of Ferromancer's
ferro.succeed(f"test ! -e /state/workspaces/{user}")

# With every Workspace busy the loop still protects and provisions, and the sweep takes no Claim for an item it
# cannot start. Two held Runs fill the pool; r3's issue is Runnable (and would stall the sweep), then a repo
# created afterwards is protected and stripped of its creator's admin within a few sweeps.
ferro.succeed("touch /run/hold")
ferro.succeed(f"({start('dev')} & {start('rev')} & wait)")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='running'\") = 2")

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

# The pull request that closes an issue need not target the default branch (a stacked one): Gitea closes the issue when it merges whatever its base is,
# which is why `closing_pulls` counts every closing pull request. Were that ever to change, such an issue would stay open and, once assigned,
# unrunnable behind its merged pull request, so this check fails first: the merge closes the issue.
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"stack","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/stack/issues", '{"title":"stacked"}', "POST") + " | grep -q 201")
ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/stack.git stack && cd stack && git push -q origin main:refs/heads/base2 && git checkout -q -b feat && echo x > x.txt && git add x.txt && {git} commit -qm feat && git push -q origin feat")
ferro.succeed(bot("dev", "/repos/ferro/stack/pulls", json.dumps({"head": "feat", "base": "base2", "title": "stacked", "body": "Closes #1"})) + " | grep -q 201")  # number 2
ferro.wait_until_succeeds(op + "/repos/ferro/stack/pulls/2/merge -X POST -d '{\"Do\":\"merge\"}'")
issue = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/stack/issues/1"))
assert issue["state"] == "closed", issue

# One repo that cannot be read never stops the sweep. With issues and pull requests both disabled Gitea answers 404 to `bad`'s issue
# listing (the route needs either unit), every time. Its assigned issue is unreachable, so the sweep skips the whole repo, logs it,
# and still starts a Run in `ok` and protects `late`, created after it. A repo with only pull requests disabled (`nopr`) is no
# such failure: its pull request listing 404s too, but it has none, so its issue gets its Run and nothing is logged for it.
paused(boss("/orgs/ferro/repos", '{"name":"bad","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201", boss("/repos/ferro/bad/issues", '{"title":"unreadable","assignees":["dev"]}', "POST") + " | grep -q 201", op + "/repos/ferro/bad -X PATCH -d '{\"has_issues\":false,\"has_pull_requests\":false}'")  # a sweep between these would read `bad` as it was, with a Runnable issue, and start a Run
ferro.succeed(f"test $(curl -s -o /dev/null -w '%{{http_code}}' -u op:hunter2hunter2 {gitea}/repos/ferro/bad/issues) = 404")
paused(boss("/orgs/ferro/repos", '{"name":"nopr","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201", op + "/repos/ferro/nopr -X PATCH -d '{\"has_pull_requests\":false}'")  # a sweep between the two would find the pull request listing of a repo it has just read as having them 404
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

# The no-progress rule: a fake Pi that only comments on its issue leaves it Runnable, and the Agent is not started on it again however many
# sweeps go by, since its own comments are no change by someone else. The Operator's comment is, and starts exactly one more Run. So does an edit by someone else
# that adds no event (ticket 85): of the issue body, or of the Operator's own earlier comment; the Agent editing its own comment after its Run does not.
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"quiet","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/quiet/issues", '{"title":"talks only","assignees":["dev"]}', "POST") + " | grep -q 201")
quiet = "select count(*) from runs where repo = 'ferro/quiet' and issue = 1"
ferro.wait_until_succeeds(f"test $({psql} \"{quiet} and state = 'succeeded'\") = 1")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
ferro.sleep(7)  # three sweeps go by: the issue is open, assigned and unchanged by anyone but dev
assert ferro.succeed(f"{psql} \"{quiet}\"").strip() == "1"
assert ferro.succeed(f"{psql} \"select agent || issue from progress_marks where repo = 'ferro/quiet'\"").strip() == "dev1"
ferro.succeed(op + "/repos/ferro/quiet/issues/1/comments -d '{\"body\":\"try again\"}'")
ferro.wait_until_succeeds(f"test $({psql} \"{quiet} and state = 'succeeded'\") = 2")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
ferro.sleep(7)  # three more: dev commented again, and that is not a change by someone else
assert ferro.succeed(f"{psql} \"{quiet}\"").strip() == "2"
comments = lambda: json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/quiet/issues/1/comments"))
mine = next(c["id"] for c in comments() if c["body"].startswith("looked at it"))
theirs = next(c["id"] for c in comments() if c["user"]["login"] == "op")
ferro.succeed(bot("dev", f"/repos/ferro/quiet/issues/comments/{mine}", '{"body":"looked at it: edited"}') + " -X PATCH | grep -q 200")
ferro.sleep(7)  # three sweeps go by: dev edited its own comment, which is no change by someone else
assert ferro.succeed(f"{psql} \"{quiet}\"").strip() == "2"
ferro.succeed(op + f"/repos/ferro/quiet/issues/comments/{theirs} -X PATCH -d '{{\"body\":\"try once more\"}}'")
ferro.wait_until_succeeds(f"test $({psql} \"{quiet} and state = 'succeeded'\") = 3")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
ferro.sleep(7)
assert ferro.succeed(f"{psql} \"{quiet}\"").strip() == "3"
ferro.succeed(op + "/repos/ferro/quiet/issues/1 -X PATCH -d '{\"body\":\"talk less, then\"}'")
ferro.wait_until_succeeds(f"test $({psql} \"{quiet} and state = 'succeeded'\") = 4")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
ferro.sleep(7)  # exactly one more Run each time
assert ferro.succeed(f"{psql} \"{quiet}\"").strip() == "4"
ferro.succeed(boss("/repos/ferro/quiet/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")

# Every Run leaves a comment (ticket 29). `quiet`'s Pi commented, so it got none of Ferromancer's: the Run started and its own, per Run. `silent`'s Pi (the default script
# comments on r2's issue, not its own) leaves none, and gets exactly one, as the Agent, so that it is no change by someone else: one Run however many sweeps go by.
assert [b.split(":")[0] for b in said("quiet", 1, "dev")] == ["Run started", "looked at it"] * 4, said("quiet", 1, "dev")
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"silent","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/silent/issues", '{"title":"says nothing","assignees":["dev"]}', "POST") + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/silent' and state = 'succeeded'\") = 1")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")  # released after the comment
ferro.sleep(7)  # three sweeps go by: the comment is the Agent's own, so the item is not Runnable again
sid = sql("select id from runs where repo = 'ferro/silent'")
assert said("silent", 1, "dev") == [f"Run started: [run {sid}]({ui}/runs/{sid}) (issue for says nothing)", f"Run {sid} ended (succeeded: settled) without a comment. [run {sid}]({ui}/runs/{sid})"], said("silent", 1, "dev")
assert said("silent", 1, "op") == [], "not as the Operator"
ferro.succeed(boss("/repos/ferro/silent/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")

# Multiple-assignee Escalation: an issue and a pull request each assigned to two Agents start no Run. Ferromancer reassigns each to the Operator alone
# and comments exactly once, however many sweeps go by. When the Operator then assigns the issue to one Agent, it is Runnable as usual.
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"multi","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/multi/issues", '{"title":"too many","assignees":["dev","boss"]}', "POST") + " | grep -q 201")
ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/multi.git multi && cd multi && git checkout -q -b feat && echo x > x.txt && git add x.txt && {git} commit -qm feat && git push -q origin feat")
ferro.succeed(bot("dev", "/repos/ferro/multi/pulls", json.dumps({"head": "feat", "base": "main", "title": "too many too", "assignees": ["dev", "boss"]})) + " | grep -q 201")  # number 2
for n in (1, 2):
    ferro.wait_until_succeeds(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/multi/issues/{n}/comments | grep -q 'multiple assignees not allowed'")
ferro.sleep(7)  # three more sweeps go by: the repeat, if there were one, would be a second comment
for n in (1, 2):
    item = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/multi/issues/{n}"))
    assert [a["login"] for a in item["assignees"]] == ["op"], item["assignees"]
    comments = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/multi/issues/{n}/comments"))
    assert [c["user"]["login"] for c in comments] == ["op"] and "multiple assignees not allowed" in comments[0]["body"], comments
assert ferro.succeed(f"{psql} \"select count(*) from runs where repo = 'ferro/multi'\"").strip() == "0"
ferro.succeed(boss("/repos/ferro/multi/pulls/2", '{"state":"closed"}', "PATCH") + " | grep -q 201")
ferro.succeed(op + "/repos/ferro/multi/issues/1 -X PATCH -d '{\"assignees\":[\"dev\"]}'")
multi = "select count(*) from runs where repo = 'ferro/multi' and issue = 1 and trigger = 'issue'"
ferro.wait_until_succeeds(f"test $({psql} \"{multi}\") -ge 1")
ferro.succeed(boss("/repos/ferro/multi/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or it would start again
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
assert ferro.succeed(f"{psql} \"select count(*) from runs where repo = 'ferro/multi'\"").strip() == "1"
