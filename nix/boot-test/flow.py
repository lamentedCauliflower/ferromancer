# The whole delivery flow, with four Agents, one per Role (boss owner, plan planner, dev implementer, rev reviewer), each Run playing
# nix/boot-test/flow-pi.py. The Operator files an idea assigned to the owner; from there Agents drive it through Gitea alone:
#   #1 idea (boss) -> #2 PRD (plan) -> #3 ticket 1, #4 ticket 2 blocked by #3, PRD blocked by both (plan, assigns dev last)
#   -> pull #5 closes #3 (dev), rev approves and merges -> #4 unblocked -> pull #6 closes #4 (dev), rev merges -> PRD Runnable again (plan closes it).
up(["boss", "dev", "rev", "plan"], [])
assert sql("select string_agg(agent, ' ' order by agent) from agents_state") == "boss dev plan rev"

ferro.succeed(boss("/orgs/ferro/repos", '{"name":"app","auto_init":true,"default_branch":"main"}', "POST") + " | grep -q 201")
ferro.wait_until_succeeds(op + "/repos/ferro/app/branch_protections/main | grep -q '\"required_approvals\":1'")
ferro.succeed(op + "/repos/ferro/app/issues -d '{\"title\":\"idea\",\"assignees\":[\"boss\"]}'")

# A Run row says succeeded before its progress mark is recorded and its Claim released, so wait for both.
ended = "select (select count(*) from runs where state = 'succeeded') || ':' || (select count(*) from claims)"
ferro.wait_until_succeeds(f"test $({psql} \"{ended}\") = 7:0", timeout=600)
ferro.sleep(7)  # three sweeps go by: a duplicate Run would have started by now
runs = "select agent || ':' || trigger || ':' || issue || ':' || state from runs order by started_at"
assert sql("select count(*) from runs") == "7" and sql("select count(*) from claims") == "0", (sql(runs), sql("select * from claims"))
runs = "select agent || ':' || trigger || ':' || issue from runs order by started_at"
assert sql(runs).split("\n") == ["boss:issue:1", "plan:issue:2", "dev:issue:3", "rev:review:5", "dev:issue:4", "rev:review:6", "plan:issue:2"], sql(runs)

# Everything landed in Gitea.
get = lambda path: json.loads(ferro.succeed(f"curl -sf -u op:hunter2hunter2 {gitea}/repos/ferro/app{path}"))
when = lambda t: __import__("datetime").datetime.fromisoformat(t).timestamp()
started = lambda agent, n: float(sql(f"select extract(epoch from started_at) from runs where agent = '{agent}' and issue = {n} order by started_at desc limit 1"))
for n in (1, 2, 3, 4):
    assert get(f"/issues/{n}")["state"] == "closed", n
for n in (5, 6):
    assert get(f"/pulls/{n}")["merged"] is True, n
# The second ticket's Run started only after the first pull request merged, the planner's second PRD Run only after both tickets closed.
assert started("dev", 4) > when(get("/pulls/5")["merged_at"])
assert started("plan", 2) > max(when(get(f"/issues/{n}")["closed_at"]) for n in (3, 4))
# The first PRD Run came before the tickets existed, so the PRD was blocked only afterwards, and then waited.
assert float(sql("select extract(epoch from started_at) from runs where agent = 'plan' order by started_at limit 1")) < when(get("/issues/3")["created_at"])
# What the Agents did, as the fake Pi printed it.
out = lambda agent, n: tool_out(sql(f"select id from runs where agent = '{agent}' and issue = {n} order by started_at limit 1"))[0].strip()
assert out("plan", 2) == "planned=#3,#4" and out("dev", 3) == "ticket=#3 pull=#5" and out("dev", 4) == "ticket=#4 pull=#6", (out("plan", 2), out("dev", 3), out("dev", 4))
assert out("boss", 1) == "prd=#2", tool_out(sql("select id from runs where agent = 'boss'"))  # to-spec's own commands: a repository created, then the PRD filed assigned to the planner alone
assert out("rev", 5) == "pull=#5 merge=200" and out("rev", 6) == "pull=#6 merge=200"
