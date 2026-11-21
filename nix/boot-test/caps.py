# The concurrency caps (ticket 33). The node's global cap is 2 (the pool). The sweep starts Runnable items oldest first until the pool is full, and never more
# than an Agent's own cap (`solo`: 1): the peak is read back from the `runs` table, which records when each Run started and ended.
up()
ferro.wait_until_succeeds(health("solo") + " | grep -qx 'true:none'")

live = "select count(*) from runs where ended_at is null"
# The most Runs (of `agent`, or any) alive at the moment one of them started, from the rows' own intervals: a Run row lives inside its Workspace's time, so a peak
# above the cap here would be a real breach.
peak = lambda agent="%": sql(f"select max(n) from (select (select count(*) from runs s where s.agent like '{agent}' and s.started_at <= r.started_at and (s.ended_at is null or s.ended_at > r.started_at)) n from runs r where r.agent like '{agent}') t")
order = lambda repo: sql(f"select string_agg(agent || issue, ',' order by id) from runs where repo = 'ferro/{repo}'")


def queue(repo, agents):
    """A repo with one issue per entry (created in order), all assigned at once with the backend frozen, so one sweep sees them all Runnable."""
    ferro.succeed(boss("/orgs/ferro/repos", json.dumps({"name": repo, "auto_init": True, "default_branch": "main"}), "POST") + " | grep -q 201")
    for n in range(len(agents)):
        ferro.succeed(boss(f"/repos/ferro/{repo}/issues", json.dumps({"title": f"item {n + 1}"}), "POST") + " | grep -q 201")
    paused(*[boss(f"/repos/ferro/{repo}/issues/{n + 1}", json.dumps({"assignees": [a]}), "PATCH") + " | grep -q 201" for n, a in enumerate(agents)])


# Global cap: five Runnable items, two Workspaces. Held Runs fill the pool; for several sweeps no third starts and the first two are the two oldest.
ferro.succeed("touch /run/hold")
queue("queue1", ["dev"] * 5)
ferro.wait_until_succeeds(f"test $({psql} \"{live}\") = 2")
for _ in range(4):  # about four sweeps
    ferro.sleep(2)
    assert sql(live) == "2", sql("select repo, issue, state from runs")
assert order("queue1") == "dev1,dev2", order("queue1")
assert sql("select count(*) from claims") == "2"  # none for the three that wait
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/queue1' and ended_at is not null\") = 5")
assert order("queue1") == "dev1,dev2,dev3,dev4,dev5", order("queue1")  # oldest first, however the Runs overlapped
assert peak() == "2", peak()  # the cap was reached, never passed
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
for n in range(1, 6):
    ferro.succeed(boss(f"/repos/ferro/queue1/issues/{n}", '{"state":"closed"}', "PATCH") + " | grep -q 201")

# An Agent's own cap: solo (cap 1) has two Runnable items and a free Workspace, and runs one at a time. Another Agent's item is not held back behind them,
# though it is the newest: it takes the free Workspace at once, ahead of solo's second item, which is older but capped.
ferro.succeed("touch /run/hold")
queue("queue2", ["solo", "solo"])
ferro.wait_until_succeeds(f"test $({psql} \"{live}\") = 1")
for _ in range(3):
    ferro.sleep(2)
    assert sql(live) == "1" and order("queue2") == "solo1", order("queue2")  # a Workspace is free, and the second item still waits
ferro.succeed(boss("/repos/ferro/queue2/issues", '{"title":"item 3","assignees":["dev"]}', "POST") + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} \"{live}\") = 2")
assert order("queue2") == "solo1,dev3", order("queue2")
ferro.sleep(4)  # solo's second item waits for its first, and the pool is full besides
assert order("queue2") == "solo1,dev3", order("queue2")
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/queue2' and ended_at is not null\") = 3")
assert order("queue2") == "solo1,dev3,solo2", order("queue2")
assert peak("solo") == "1", peak("solo")
assert peak() == "2", peak()
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")

# Ticket 98: an idle Chat Run holds its Agent's own cap. `solo` (cap 1, chatable) answers a message and sits idle; an issue assigned to it is
# Runnable, and the evaluator drops it for solo's cap with nothing to show for it. The sweep ends solo's idle Chat Run early, as it would for a
# full pool, and the Task Run takes the Workspace long before the 30 s idle timeout. A message to another of solo's Conversations, while it is at
# that cap, is refused for the cap alone (one Workspace is in use, so not the pool), which the UI shows as it reads the body.
operator()
ferro.succeed("touch /run/hold")  # holds the Task Run's Pi, so it stays the live Run
cid = chat_post("/api/conversations", {"agent": "solo"})[1]["id"]
status, m = ask(cid, "$ echo idle")
chat = m["run"]
assert status == 202 and sql(live) == "1", sql("select agent || trigger from runs where ended_at is null")
other = chat_post("/api/conversations", {"agent": "solo"})[1]["id"]
assert chat_post(f"/api/conversations/{other}/messages", {"text": "hello"}) == (429, "solo is at its limit of 1 Runs")
ended = lambda r: f"{psql} \"select state from runs where id = {r}\" | grep -qx succeeded"
early = lambda r, secs: f"{psql} \"select ended_at - started_at < interval '{secs} seconds' from runs where id = {r}\" | grep -qx t"
queue("queue3", ["solo"])
ferro.wait_until_succeeds(ended(chat))  # given up for the waiting item…
ferro.succeed(early(chat, 30))  # …well before its idle timeout
assert sql(f"select state || ':' || exit_reason from runs where id = {chat}") == "succeeded:settled", sql(f"select state || ':' || exit_reason from runs where id = {chat}")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/queue3'\") = 1", timeout=60)
assert order("queue3") == "solo1", order("queue3")
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/queue3' and ended_at is not null\") = 1")
assert peak("solo") == "1", peak("solo")  # the chat and the task never held the cap together
ferro.succeed(boss("/repos/ferro/queue3/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")
