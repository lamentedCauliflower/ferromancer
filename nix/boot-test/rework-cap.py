# The Rework cap: three rounds, then the pull request goes to the Operator; for an implementer's and an owner's pull request.
# The rest of the review flow is in the `review` check.
up()
unhealthy_ghoul()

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
