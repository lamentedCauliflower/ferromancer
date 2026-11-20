# The sweep starts a Task Run for an issue assigned to an Agent, once nothing open blocks it. Blocked by an open
# issue it waits; the closed blocker is still in Gitea's dependency list and must not matter.
up()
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

# The review trigger: an implementer opens a pull request that closes an issue and requests the reviewer. The reviewer's
# Run starts on the pull request, in a Workspace checked out at its head, comments there, approves and merges.
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"r5","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/r5/issues", '{"title":"ship it"}', "POST") + " | grep -q 201")
# The pull request's branch is named to hurt: a leading `-` (an option to git fetch, here one that runs a command, which would leave `pwned`),
# and `%` and `$` (which systemd expands in a command line). Only the pull request's number may reach the seed.
br = "--upload-pack=touch${IFS}pwned-%h-%H-${HOME}-$$"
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
assert {"rev", "again=rev", "reworked"} <= set(out[5].splitlines()), out[5]  # the implement skill's re-request found who asked for changes, and rev is pending again
assert ferro.succeed("git -C /tmp/rw ls-remote origin refs/pull/2/head").split()[0] != headw  # the fix is in the pull request

# Two reviewers in series through a Rework, by the code-review and implement skills' own commands (ticket 50). The ticket names rev2 then rev. rev2 asks for changes, so the
# implementer's Rework asks again with rev2 first and rev, still pending, withdrawn and asked after it (`cancel-request`, then `request`). rev2 reviews again, pushes a small fix of its
# own, approves and tries to merge (Gitea refuses: rev is still to review), then rev asks for changes, the Rework asks rev alone, and rev, the last, approves and merges.
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"rw2","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/rw2/issues", json.dumps({"title": "two reviewers", "body": "## What to build\n\nA file.\n\n## Reviewers\n\n1. rev2\n2. rev\n"}), "POST") + " | grep -q 201")  # number 1
ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/rw2.git rw2 && cd rw2 && git checkout -q -b feat && echo from-the-pr > pr.txt && git add pr.txt && {git} commit -qm feat && git push -q origin feat")
ferro.succeed(bot("dev", "/repos/ferro/rw2/pulls", json.dumps({"head": "feat", "base": "main", "title": "two in series", "body": "Closes #1", "assignees": ["dev"]})) + " | grep -q 201")  # number 2
ferro.succeed(bot("dev", "/repos/ferro/rw2/pulls/2/requested_reviewers", '{"reviewers":["rev2","rev"]}') + " | grep -q 201")
runs2 = "select agent || ':' || trigger from runs where repo = 'ferro/rw2' and issue = 2 and state = 'succeeded' order by started_at"
ferro.wait_until_succeeds(f"test \"$({psql} \"{runs2}\" | tr '\\n' ' ')\" = 'rev2:review dev:rework rev2:review rev:review dev:rework rev:review '", timeout=300)
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
pull = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/rw2/pulls/2"))
assert pull["merged"] is True and pull["state"] == "closed", pull
ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/rw2/issues/1 | grep -q '\"state\":\"closed\"'")  # the ticket, closed by the merge
ferro.sleep(5)  # two sweeps go by: nothing more starts
assert ferro.succeed(f"{psql} \"select count(*) from runs where repo = 'ferro/rw2'\"").strip() == "6"
reviews = [(r["user"]["login"], r["state"]) for r in json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/rw2/pulls/2/reviews")) if r["state"] in ("APPROVED", "REQUEST_CHANGES")]
assert reviews == [("rev2", "REQUEST_CHANGES"), ("rev2", "APPROVED"), ("rev", "REQUEST_CHANGES"), ("rev", "APPROVED")], reviews
by_run = lambda agent, trigger, nth: ferro.succeed(f"{psql} \"select id from runs where repo = 'ferro/rw2' and agent = '{agent}' and trigger = '{trigger}' order by started_at limit 1 offset {nth}\"").strip()
lines = lambda rid: [e["result"]["content"][0]["text"] for e in map(json.loads, ferro.succeed(f"cat /state/ferromancer/runs/{rid}.jsonl").splitlines()) if e["type"] == "tool_execution_end"][5].splitlines()
# rev2's first review: the ticket found, the skill's request-changes, nobody else yet.
first = lines(by_run("rev2", "review", 0))
assert {"ticket #1", "not last: rev", "requested-changes"} <= set(first), first
# The first Rework asked again in the ticket's order: rev2, who asked for changes, and rev, withdrawn and asked after it.
rework1 = lines(by_run("dev", "rework", 0))
assert {"again=rev2", "pending=rev", "reworked"} <= set(rework1), rework1
# rev2's second review: its own small fix pushed to the pull request's branch (a reviewer may push), approved, and the merge it should not have tried is left to rev.
second = lines(by_run("rev2", "review", 1))
assert {"pushed", "others still review"} <= set(second), second
# rev asked for changes, and the second Rework asked rev alone.
assert "requested-changes" in lines(by_run("rev", "review", 0))
rework2 = lines(by_run("dev", "rework", 1))
assert {"again=rev", "pending=", "reworked"} <= set(rework2), rework2
final = lines(by_run("rev", "review", 1))
assert {"last", "merged"} <= set(final), final
ferro.succeed("git -C /tmp/rw2 fetch -q origin main && git -C /tmp/rw2 show origin/main:tidy.txt | grep -qx tidy")  # rev2's fix is on main

# The Rework cap: a reviewer that always requests changes and an author that only pushes an empty commit go three rounds. The fourth request-changes
# starts no Run: Ferromancer assigns the pull request to the Operator alone with one comment, however many sweeps go by. When the Operator then assigns it
# to the author again, a Rework Run starts as usual (a fresh count of cycles). Rework is for whichever Agent opened the pull request, so the author is the
# implementer `dev` (repo `cap`) and then the owner `boss` (repo `capo`, a docs pull request).
for repo, who in [("cap", "dev"), ("capo", "boss")]:
    ferro.succeed(boss("/orgs/ferro/repos", f'{{"name":"{repo}","auto_init":true,"default_branch":"main"}}', "POST") + " | grep -q 201")
    ferro.succeed(boss(f"/repos/ferro/{repo}/issues", '{"title":"unassigned, so the pull request is number 2"}', "POST") + " | grep -q 201")
    ferro.succeed(f"cd /tmp && git clone -q http://{who}:$({tok.format(who)})@127.0.0.1/gitea/ferro/{repo}.git {repo} && cd {repo} && git checkout -q -b feat && echo from-the-pr > pr.txt && git add pr.txt && {git} commit -qm feat && git push -q origin feat")
    ferro.succeed(bot(who, f"/repos/ferro/{repo}/pulls", json.dumps({"head": "feat", "base": "main", "title": "never good enough", "assignees": [who]})) + " | grep -q 201")  # number 2
    ferro.succeed(bot(who, f"/repos/ferro/{repo}/pulls/2/requested_reviewers", '{"reviewers":["rev"]}') + " | grep -q 201")
    capruns = f"select agent || ':' || trigger from runs where repo = 'ferro/{repo}' and issue = 2 and state = 'succeeded' order by started_at"
    ferro.wait_until_succeeds(f"test \"$({psql} \"{capruns}\" | tr '\\n' ' ')\" = '{f'rev:review {who}:rework ' * 3}rev:review '")
    ferro.wait_until_succeeds(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/{repo}/issues/2/comments | grep -q 'Rework cap reached (3 cycles)'")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
    ferro.sleep(7)  # three more sweeps go by: the repeat, if there were one, would be a second comment or a fourth Rework
    item = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/{repo}/issues/2"))
    assert [a["login"] for a in item["assignees"]] == ["op"], item["assignees"]
    comments = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/{repo}/issues/2/comments"))
    capped = [c["user"]["login"] for c in comments if "Rework cap reached (3 cycles)" in c["body"]]
    assert capped == ["op"], comments
    assert ferro.succeed(f"{psql} \"select count(*) from runs where repo = 'ferro/{repo}'\"").strip() == "7"
    ferro.succeed(op + f"/repos/ferro/{repo}/issues/2 -X PATCH -d '{{\"assignees\":[\"{who}\"]}}'")
    capwork = f"select count(*) from runs where repo = 'ferro/{repo}' and issue = 2 and trigger = 'rework'"
    ferro.wait_until_succeeds(f"test $({psql} \"{capwork}\") = 4")
    ferro.succeed(boss(f"/repos/ferro/{repo}/pulls/2", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or the rounds would go on
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from runs where ended_at is null') = 0")
    ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
    assert ferro.succeed(f"{psql} \"{capwork}\"").strip() == "4"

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

# The no-progress rule: a fake Pi that only comments on its issue leaves it Runnable, and the Agent is not started on it again however many
# sweeps go by, since its own comments are no change by someone else. The Operator's comment is, and starts exactly one more Run.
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
ferro.succeed(boss("/repos/ferro/quiet/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")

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
