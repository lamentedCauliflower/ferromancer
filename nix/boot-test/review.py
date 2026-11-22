# The review flow: the review trigger, reviewers in series, then Rework, also through two reviewers by the skills' own commands, with a reviewer whose push to the pull request's branch Gitea refuses.
# The sweep's other triggers, claims and edge repos, and the no-progress rule, are Rust tests on the real-Gitea harness (`src/testgitea.rs`, ticket 123); the Rework cap is `rework-cap`.
up()
unhealthy_ghoul()


def request_both(repo):
    """Ask rev2, then rev, for a review of the pull request in one call, and nothing holds the sweep back: Gitea adds them one at a time, and the sweep waits until the requests have been quiet (ticket 96)."""
    ferro.succeed(bot("dev", f"/repos/ferro/{repo}/pulls/2/requested_reviewers", '{"reviewers":["rev2","rev"]}') + " | grep -q 201")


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
assert [b["name"] for b in json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r5/branches?limit=50"))] == ["main"], "the merged head branch stayed"  # it went with the merge (ticket 101)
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
request_both("r6")
timeline = json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/r6/issues/2/timeline"))
assert [c["assignee"]["login"] for c in timeline if c["type"] == "review_request"] == ["rev2", "rev"], timeline  # the events the sweep's wait reads, in request order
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
# implementer's Rework asks again with rev2 first and rev, still pending, withdrawn and asked after it (`cancel-request`, then `request`). rev2 reviews again, tries to push a fix of its
# own (refused: a reviewer reads code only, ticket 92), approves and tries to merge (Gitea refuses: rev is still to review), then rev asks for changes, the Rework asks rev alone, and rev, the last, approves and merges.
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"rw2","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/rw2/issues", json.dumps({"title": "two reviewers", "body": "## What to build\n\nA file.\n\n## Reviewers\n\n1. rev2\n2. rev\n"}), "POST") + " | grep -q 201")  # number 1
ferro.succeed(f"cd /tmp && git clone -q http://dev:$({tok.format('dev')})@127.0.0.1/gitea/ferro/rw2.git rw2 && cd rw2 && git checkout -q -b feat && echo from-the-pr > pr.txt && git add pr.txt && {git} commit -qm feat && git push -q origin feat")
ferro.succeed(bot("dev", "/repos/ferro/rw2/pulls", json.dumps({"head": "feat", "base": "main", "title": "two in series", "body": "Closes #1", "assignees": ["dev"]})) + " | grep -q 201")  # number 2
request_both("rw2")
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
# rev2's second review: its push to the pull request's branch is refused, it approves, and the merge it should not have tried is left to rev.
second = lines(by_run("rev2", "review", 1))
assert {"push-refused", "others still review"} <= set(second), second
# rev asked for changes, and the second Rework asked rev alone.
assert "requested-changes" in lines(by_run("rev", "review", 0))
rework2 = lines(by_run("dev", "rework", 1))
assert {"again=rev", "pending=", "reworked"} <= set(rework2), rework2
final = lines(by_run("rev", "review", 1))
assert {"last", "merged"} <= set(final), final
ferro.succeed("git -C /tmp/rw2 fetch -q origin main && git -C /tmp/rw2 show origin/main:fix2.txt")  # the authors' fixes are on main ...
ferro.fail("git -C /tmp/rw2 show origin/main:tidy.txt")  # ... and rev2's refused one is not
