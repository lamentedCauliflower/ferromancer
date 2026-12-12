# Runs: the backend starts the fake Pi as a transient unit under a pool user, in a home that is empty at start
# and wiped at the end; the Run row records the lifecycle and the events land in a session file.
up()
ferro.succeed("test $(" + start("ghost").replace("curl -sf", "curl -s -o /dev/null -w '%{http_code}'") + ") = 404")
ferro.fail(f"sudo -u pool1 curl -sf {sock} -d '{{}}'")  # a Workspace cannot reach the socket
# Left over (by a crash): must be gone when the Run starts, and wiping it must not follow a symlink out of the Workspace.
ferro.succeed("mkdir -p /state/keep /state/workspaces/pool1/home /state/workspaces/pool2/home && touch /state/keep/f /state/workspaces/pool1/home/stale /state/workspaces/pool2/home/stale")
ferro.succeed("ln -s /state/keep /state/workspaces/pool1/home/out && ln -s /state/keep /state/workspaces/pool2/out")
ferro.succeed(f"({start('dev')} & {start('rev')} & wait)")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='running'\") = 2")
ferro.wait_until_succeeds("pgrep -u pool1 fake-pi && pgrep -u pool2 fake-pi")  # two Runs, two users, same time (the row says running once the prompt is queued, slightly before the unit is up)
# Only a Chat Run's Pi is started with the ask_operator extension (`-e`, in the chat-questions check): these are Task Runs, which have no such tool.
assert all(argv(u).strip().endswith("fake-pi") and " -e " not in argv(u) and "ask-operator" not in argv(u) for u in ["pool1", "pool2"]), argv("pool1")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='succeeded'\") = 2")
users = set()
for row in ferro.succeed(f"{psql} 'select id, workspace_user, exit_reason, ended_at >= started_at, agent from runs order by id'").splitlines():
    rid, user, reason, ordered, agent = row.split("|")
    assert (reason, ordered) == ("settled", "t"), row
    events = run_events(rid)
    out = [e["result"]["content"][0]["text"] for e in events if e["type"] == "tool_execution_end"]
    assert out[0].strip() == user, out  # the pool user, not root (initdb refuses root): its own uid, though Podman is uid 0 of the Run's namespace
    assert out[1].strip() == "0", out  # home empty at start
    assert "Permission denied" in out[3], out  # the other Run's home is unreadable
    assert out[4].strip() == f"/run/{user}", out
    assert events[-1]["type"] == "agent_settled"
    assert out[6].splitlines()[:3] == [f"own={user}", "internet=hello-internet", "gitea=200"], out  # same port in both Runs, outbound, Gitea on its own loopback
    assert out[6].splitlines()[3] not in ("dns=", "dns=127.0.0.53"), out  # the upstream resolver, not nothing (the mask hid the stub) and not the stub, which is the guest's loopback
    assert out[9].strip() == "tmp=1 vartmp=1 shm=1 ipc=1", out  # only its own leftovers, none of the other Run's or an earlier one's
    # Each Run was pointed at its own Agent's bundle, a writable copy of it, with telemetry and update checks off.
    head, writable, settings, *prompt = out[10].splitlines()
    assert head == f"dir=/run/{user}/pi-agent telemetry=0 offline=1 skip=1" and writable == "writable", out[10]
    settings = json.loads(settings)
    keys = {"dev": ("anthropic", "sk-test"), "rev": ("other", "sk-other")}
    assert (settings["defaultProvider"], settings["defaultModel"], settings["enableInstallTelemetry"]) == (keys[agent][0], "m", False), settings
    assert out[11].strip() == f"key={keys[agent][1]}", out[11]  # its own Agent's provider key, as Pi's models.json names it
    assert out[12].splitlines() == (["coding-standards", "ferro", "hi", "implement", "resolve", "tdd", "---", "name: hi", "description: Say hi.", "---", "Hi."] if agent == "dev" else ["coding-standards", "ferro", "review"]) + ["name: ferro", "# Ferromancer", "name: coding-standards", "# Rust", "# devenv"], out[12]  # `ferro` (ticket docs/04: its SKILL.md and glossary readable), `coding-standards` (coding-standards 02: its SKILL.md and pages readable), its Role's default skills (tickets 49, 50) and its own
    role = {"dev": "implementer", "rev": "reviewer"}[agent]
    assert "\n".join(prompt) == "\n\n".join([prompts["base"].replace("@operator@", "op").replace("@org@", "ferro").strip(), prompts[role].strip(), agent.upper() + "-PROMPT"]), prompt  # base, then Role, then the Agent's own
    assert (settings.get("defaultThinkingLevel"), settings.get("defaultTools")) == (("high", ["-bash"]) if agent == "dev" else (None, None)), settings
    users.add(user)
assert users == {"pool1", "pool2"}, users
for u in ["pool1", "pool2"]:
    ferro.succeed(f"test ! -e /state/workspaces/{u} && test ! -e /run/{u}")  # wiped at the end
ferro.succeed("test -e /state/keep/f")  # the symlinks in the stale Workspaces were removed, not followed
ferro.succeed("mkdir -p /state/workspaces/pool1/x && systemd-tmpfiles --create --remove && test ! -e /state/workspaces/pool1")  # and what a crash left goes at boot
# A Pi that dies mid-Run fails the Run and still releases and wipes its Workspace.
ferro.succeed(start("dev"))
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='running'\") = 1")
ferro.wait_until_succeeds("pkill -KILL fake-pi")
ferro.wait_until_succeeds(f"{psql} \"select state || ': ' || exit_reason from runs where id = 3\" | grep -qx 'failed: pi exited before settling'")
for u in ["pool1", "pool2"]:
    ferro.succeed(f"test ! -e /state/workspaces/{u} && test ! -e /run/{u}")
ferro.wait_until_fails("pgrep passt")  # pasta went with the unit
# Stopping the unit takes pasta with it too.
ferro.succeed("touch /run/hold")  # keeps the Run alive
ferro.succeed(start("dev"))
ferro.wait_until_succeeds("pgrep passt && pgrep fake-pi")
ferro.succeed("systemctl stop $(systemctl list-units --plain --no-legend 'ferro-run-*' | cut -d' ' -f1)")
ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = 4\" | grep -qx failed")
ferro.succeed("rm /run/hold")
ferro.wait_until_fails("pgrep passt")

# The Run timeout (`timer` has 20 s, ferro-run's RuntimeMaxSec): a Task Run that has background processes up and sleeps past it
# is killed with everything it started, recorded as timed_out, its Claim released, and its Workspace free for the next Run.
ferro.succeed("touch /run/hold")
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"tm","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/tm/issues", '{"title":"slow","assignees":["timer"]}') + " | grep -q 201")
timed = f"{psql} \"select workspace_user from runs where agent = 'timer'\""
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where agent = 'timer' and state = 'running'\") = 1")
slow_user = ferro.succeed(timed).strip()
ferro.wait_until_succeeds(f"pgrep -u {slow_user} -f 'http[.]server'")  # its background processes are up
assert sql("select repo || issue from claims") == "ferro/tm1"
ferro.succeed(boss("/repos/ferro/tm/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")  # or the sweep would start it again
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where agent = 'timer'\" | grep -qx 'timed_out:run timeout of 20s'")
late = float(sql("select extract(epoch from ended_at - started_at) - 20 from runs where agent = 'timer'"))
assert 0 <= late < 10, late  # killed at the limit (the row starts a moment before the unit), not after a long stop timeout
ferro.fail(f"pgrep -u {slow_user}")  # nothing of the Run is left
ferro.succeed(f"test ! -e /state/workspaces/{slow_user} && test ! -e /run/{slow_user}")
ferro.fail("systemctl list-units --plain --no-legend 'ferro-run-*' | grep -q .")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")  # the Claim goes after the Run's Gitea comment and mark (ticket 86), not with its row
# Every Task Run leaves a comment (ticket 29): this Pi said nothing on its issue, so Ferromancer, as the Agent, states the exit and its reason once, linking to the Run.
tid = sql("select id from runs where agent = 'timer'")
assert said("tm", 1, "timer") == [f"Run started: [run {tid}]({ui}/runs/{tid}) (issue for slow)", f"Run {tid} ended (timed_out: run timeout of 20s) without a comment. [run {tid}]({ui}/runs/{tid})"], said("tm", 1, "timer")
ferro.succeed("rm /run/hold")
ferro.succeed(start("dev"))  # the Workspace is free: this Run takes the same user
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || workspace_user from runs where agent = 'dev' order by id desc limit 1\" | grep -qx 'succeeded:{slow_user}'")

# A Task Run whose Pi dies is failed, and says so on its item the same way.
ferro.succeed("touch /run/hold")
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"fl","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/fl/issues", '{"title":"dies","assignees":["dev"]}') + " | grep -q 201")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where repo = 'ferro/fl' and state = 'running'\") = 1")
ferro.wait_until_succeeds("pkill -KILL fake-pi")
ferro.wait_until_succeeds(f"{psql} \"select state || ': ' || exit_reason from runs where repo = 'ferro/fl'\" | grep -qx 'failed: pi exited before settling'")
ferro.wait_until_succeeds(f"test $({psql} 'select count(*) from claims') = 0")  # released after the comment
fid = sql("select id from runs where repo = 'ferro/fl'")
assert said("fl", 1, "dev")[1:] == [f"Run {fid} ended (failed: pi exited before settling) without a comment. [run {fid}]({ui}/runs/{fid})"], said("fl", 1, "dev")
ferro.succeed(boss("/repos/ferro/fl/issues/1", '{"state":"closed"}', "PATCH") + " | grep -q 201")
ferro.succeed("rm /run/hold")

# gt (ticket 89) is on the guest's PATH, offline, and in a Task Run it acts as the Run's Agent against Gitea on the Run's loopback
# (GITEA_TOKEN and GITEA_CLI_HOST in the environment). The token is in the Run's environment and nowhere else: no file, no argv
# (git's credential helper reads it from the environment too: the clone worked), no transcript.
ferro.succeed("gt --version | grep 'gt version 2.0.0' >/dev/null")  # not -q: grep quitting early would SIGPIPE gt under pipefail (flaked once under load)
ferro.succeed("s=$(gt schema) && grep -q '\"commands\"' <<<\"$s\"")  # not `gt schema | grep -q`: grep -q quits early, gt gets SIGPIPE, and pipefail makes that 141
ferro.succeed("touch /run/hold")
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"gtr","auto_init":true,"default_branch":"main"}') + " | grep -q 201")
ferro.succeed(boss("/repos/ferro/gtr/issues", '{"title":"gt","assignees":["dev"]}') + " | grep -q 201")
ferro.wait_until_succeeds(f"{psql} \"select count(*) from runs where repo = 'ferro/gtr' and state = 'running'\" | grep -qx 1")
grun, guser = sql("select id || ' ' || workspace_user from runs where repo = 'ferro/gtr'").split()
wait_line(grun, r"issues=\[{")
gt = dict(l.split("=", 1) for l in next(o for o in tool_out(grun) if "gt-done" in o).splitlines() if "=" in l)
assert "-gitea-cli-2.0.0/bin/gt" in ferro.succeed(f"readlink -f {gt['path']}"), gt  # Gitea's gt, not nixpkgs' USB one
assert gt["login"] == "dev" and json.loads(gt["issues"]) == [{"number": 1}], gt
# Gitea's root URL is not reachable from a Run (ticket 90): git is sent to its loopback port, so the API's clone_url clones; gt's own clone refuses, as documented.
assert gt["html-url"] == "http://localhost/gitea/ferro/gtr" and gt["clone-url"] == "http://localhost/gitea/ferro/gtr.git", gt
assert gt["cloned"] == "main" and gt["gt-clone"] == "1", gt
assert gt["environment"] == "2", gt  # the Config Mirror's ENVIRONMENT.md, read with gt from inside the Workspace: its org and the Ferro's cap of two Runs
assert gt["token-files"].startswith("0 ") and not gt["token-files"].endswith("=0"), gt  # nothing in the home holds the token (the control finds the Agent's name in files there)
gtoken, gpid = sql("select token from agent_tokens where agent = 'dev'"), ferro.succeed(f"pgrep -u {guser} fake-pi").strip()
assert sorted(ferro.succeed(f"grep -az '^GITEA_' /proc/{gpid}/environ | tr '\\0' '\\n'").splitlines()) == ["GITEA_CLI_HOST=http://127.0.0.1:3000", f"GITEA_TOKEN={gtoken}"]
status, denied = ferro.execute(f"sudo -u ferromancer cat /proc/{gpid}/environ 2>&1")
assert status != 0 and "Permission denied" in denied and gtoken not in denied, denied
for reader in ["ferromancer", "gitea"]:
    ps = ferro.succeed(f"sudo -u {reader} ps -eo args")
    assert "fake-pi" in ps and gtoken not in ps, reader  # control: the Run's Pi is listed
assert gtoken not in ferro.succeed(f"cat /state/ferromancer/runs/{grun}.jsonl")
assert ferro.succeed(f"printf %s {gtoken} | grep -rlaF -f - /state/workspaces /run/{guser} || true") == ""
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {grun}\" | grep -qx succeeded")

# The backend's user has no systemd rights of its own: not as root, another system user or no user, not under
# another unit name, and it cannot touch gitea, postgresql or nginx. Its one way in is the ferro-run helper.
be = "sudo -u ferromancer "
ferro.fail(be + "systemd-run --system --unit=ferro-run-98 -p User=root true")
ferro.fail(be + "systemd-run --system --unit=ferro-run-98 -p User=gitea true")
ferro.fail(be + "systemd-run --system --unit=ferro-run-98 true")
ferro.fail(be + "systemd-run --system --unit=evil -p User=pool1 true")
for u in ["gitea", "postgresql", "nginx"]:
    for verb in ["stop", "restart", "reload"]:
        ferro.fail(be + f"systemctl {verb} {u}")
    ferro.fail(be + f"systemctl set-property {u} CPUWeight=1")
    ferro.succeed(f"systemctl is-active {u}")
ferro.fail(be + "systemctl start ferro-run-98.service")
ferro.fail(be + "systemctl kill ferromancer")
helper = ferro.succeed(be + "sudo -n -l | grep -o '/nix/store/[^ ]*ferro-run$'").strip()
sudo = be + "sudo -n " + helper
ferro.succeed(sudo + " start 98 pool1 dev -- true")  # control: the helper does start a pool user's Run
# No specifier or variable is expanded in an argument, nor is one that looks like an option (ticket 124: a seed's checkout ref is only ever
# `refs/pull/N/head`, never a pull request's branch name, and `review.py`'s branch named to hurt is a Rust test now; this is its systemd part).
harms = "--upload-pack=touch${IFS}pwned-%h-%H-${HOME}-$$"  # not an f-string: ${...} and $$ are the shell's
ferro.succeed(sudo + " start 98 pool1 dev -- sh -c 'test \"$1\" = \"$2\"' sh " + shlex.quote(harms) + " " + shlex.quote(harms))
for refused in ["start 98 root dev -- id", "start 98 gitea dev -- id", "start 98 \"\" dev -- id", "start 98 pool9 dev -- id", "start 98 pool1 dev id",
                "start 98 pool1 ghost -- id", "start 98 pool1 dev chat -- id", "start 98 pool1 dev chat x -- id", "start 98 pool1 dev chat ../1 -- id", "start 98 pool1 dev chat 1 id", "start 98 pool1 /nix/store -- id", "start 98 pool1 -- id", "start evil pool1 dev -- id", "stop gitea", "stop 1.service", "restart 98"]:
    ferro.fail(sudo + " " + refused)
ferro.fail(be + "sudo -n /run/current-system/sw/bin/id")  # no other root command
ferro.fail("sudo -u pool1 sudo -n " + helper + " start 98 pool1 -- true")  # nor may a Workspace use it

# Two held Runs fill the pool.
ferro.succeed("touch /run/hold")
ferro.succeed(f"({start('dev')} & {start('rev')} & wait)")
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where state='running'\") = 2")
# Each held Run is in a namespace of its own, which only its own listeners, outbound traffic and the Gitea forward cross.
# Probe from inside each one (nsenter into the fake Pi's namespaces). curl exits 0 on any HTTP answer, 7 on a refusal.
in_ns = lambda u, cmd: f"nsenter -t $(pgrep -u {u} fake-pi) -U -n --preserve-credentials -- {cmd}"
probe = lambda u, host, port: in_ns(u, f"curl -s -m 3 -o /dev/null http://{host}:{port}/")
for u in ["pool1", "pool2"]:
    ferro.wait_until_succeeds(in_ns(u, f"curl -sf -m 3 http://127.0.0.1:400{u[-1]}/who"))  # bound its two ports
addrs = ferro.succeed("ip -4 -o addr show | awk '{print $4}' | cut -d/ -f1").split()  # 127.0.0.1 and every guest address
gw = ferro.succeed(in_ns("pool1", "ip -4 route show default")).split()[2]
# Everything a Run can reach, by loopback, the gateway or any guest address, across the guest's own services (nginx,
# the backend, Postgres, Gitea) and every Run's ports. Only its own listeners, and Gitea on the loopback forward, answer.
for u in ["pool1", "pool2"]:
    own = ferro.succeed(in_ns(u, "ip -4 -o addr show scope global")).split()[3].split("/")[0]  # pasta copies a guest address in
    reached = {(h, p) for h in ["127.0.0.1", gw, fakehost_ip, outside_ip, lan_ip, allowed_ip, dns_ip, outside_lan_ip] + addrs for p in [80, 8000, 8080, 5432, 3000, 4000, 4001, 4002]
               if ferro.execute(probe(u, h, p))[0] == 0}
    mine = 4000 + int(u[-1])
    # Only the outside node's public address and the one address the allow option opens answer on 8000 beyond the Run's own ports: the
    # guest's other addresses (where pasta would connect from the host side), the stand-in for the hypervisor's host (fakehost), the LAN
    # (ticket 136: another address of fakehost, and the outside node's own private one) and the DNS server's other ports are dropped by uid.
    assert reached == {("127.0.0.1", 3000), ("127.0.0.1", 4000), ("127.0.0.1", mine), (own, 4000), (own, mine), (outside_ip, 8000), (allowed_ip, 8000)}, (u, reached)
for port in [80, 8080, 3000]:
    ferro.succeed(f"curl -s -m 3 -o /dev/null http://127.0.0.1:{port}/")  # control: the same services answer outside the Runs
ferro.succeed(f"curl -sf -m 3 http://{fakehost_ip}:8000/ | grep -q hello-host")  # control: the guest itself reaches fakehost
# Every private, link-local and CGNAT range (ticket 136), both families, by the pool user's uid and the Nix build users' gid. fakehost takes an
# address in each (the VLAN's own 192.168/16 ones are above) and the guest a route to it; the guest as root reaches each, a pool or build user
# does not. Pool and build users stand for pasta and a fixed-output build, which send as them. (Link-local is fakehost's own, scoped to eth1.)
fe80 = fakehost.succeed("ip -6 -o addr show dev eth1 scope link | awk '{print $4}' | cut -d/ -f1").strip()
ranges = {"10/8": "10.9.0.1", "172.16/12": "172.20.0.1", "169.254/16": "169.254.9.1", "100.64/10": "100.100.0.1", "fc00::/7": "fd00:9::1"}
for a in ranges.values():
    fakehost.succeed(f"ip addr add {a}/{128 if ':' in a else 32} dev eth1" + (" nodad" if ":" in a else ""))  # nodad: usable at once
    ferro.succeed(f"ip route add {a}/{128 if ':' in a else 32} dev eth1")
for a in [*ranges.values(), lan_ip, fe80 + "%25eth1"]:
    url = f"http://[{a}]:8000/" if ":" in a else f"http://{a}:8000/"
    ferro.succeed(f"curl -sg -m 3 {url} | grep -q hello-host")  # control
    for user in ["pool1", "nixbld1"]:
        ferro.fail(f"sudo -u {user} curl -sg -m 3 -o /dev/null {url}")
for user in ["pool1", "nixbld1"]:
    ferro.succeed(f"sudo -u {user} curl -sg -m 3 http://{allowed_ip}:8000/ | grep -q hello-host")  # what the allow option names
# Nothing a Run binds is reachable from the guest or from another machine.
for host in addrs:
    for port in [4000, 4001, 4002]:
        ferro.fail(f"curl -s -m 3 -o /dev/null http://{host}:{port}/")
        if host != "127.0.0.1":
            outside.fail(f"curl -s -m 3 -o /dev/null http://{host}:{port}/")
# Each Run left files and a message queue behind that the guest does not see.
ferro.succeed("test -z \"$(ls /tmp/m* /var/tmp/m* /dev/shm/m* 2>/dev/null)\"")
ferro.succeed("test $(ipcs -q | grep -c '^0x') = 0")
ferro.succeed("test $(pgrep -c passt) = 2")  # one per Run (pasta is passt under another name; its process is passt.avx2 or passt)
# Each held Run's unit holds its own Agent's provider key as a credential and exports it to Pi, and nobody else sees it:
# not the other Run's user, the backend, argv, the unit's properties (Environment), another process's environment
# or any file but the credentials. Every "cannot" below says why (EACCES, not a typo), and each search has a control
# that it finds the real thing, so an empty answer cannot mean a search that looks nowhere.
# The patterns are written `[s]k-...` so that grep's own command line does not match.
holders, creds = {}, []
for u, other in [("pool1", "pool2"), ("pool2", "pool1")]:
    hrun, who = sql(f"select id || ' ' || agent from runs where workspace_user = '{u}' and state = 'running'").split()
    hkey = {"dev": "sk-test", "rev": "sk-other"}[who]
    hunit, hcred = f"ferro-run-{hrun}.service", f"/run/credentials/ferro-run-{hrun}.service/provider-key"
    pid = ferro.succeed(f"pgrep -u {u} fake-pi").strip()
    holders[hkey], creds = (pid, u), creds + [hcred]
    assert ferro.succeed(f"sudo -u {u} cat {hcred}").strip() == hkey
    assert ferro.succeed(f"grep -az ^FERRO_API_KEY= /proc/{pid}/environ | tr -d '\\0'").strip() == f"FERRO_API_KEY={hkey}"  # Pi's environment
    # The Brave key (ticket 18) reaches Pi the same way: a credential only this Run's user reads, exported to Pi.
    wcred = hcred.replace("provider-key", "web-search-key")
    assert ferro.succeed(f"sudo -u {u} cat {wcred}").strip() == "sk-web"
    assert ferro.succeed(f"grep -az ^BRAVE_SEARCH_API_KEY= /proc/{pid}/environ | tr -d '\\0'").strip() == "BRAVE_SEARCH_API_KEY=sk-web"
    ferro.fail(f"sudo -u {other} cat {wcred}")
    for reader in [other, "ferromancer", "gitea"]:
        for path in [hcred, f"/proc/{pid}/environ"]:
            status, out = ferro.execute(f"sudo -u {reader} cat {path} 2>&1")
            assert status != 0 and "Permission denied" in out and hkey not in out, (reader, path, out)
    show = ferro.succeed(f"systemctl show {hunit}")
    props = dict(l.split("=", 1) for l in show.splitlines() if "=" in l)
    assert (props["Id"], props["ActiveState"]) == (hunit, "active"), props  # control: the running unit's own properties
    assert props["Slice"] == "ferro-runs.slice", props["Slice"]  # the Runs' one memory budget, which keeps them off Gitea's and Postgres's RAM
    assert ferro.succeed("systemctl show -p MemoryMax --value ferro-runs.slice").strip() not in ["", "infinity"]
    assert "FERRO_API_KEY" not in props["Environment"] and "sk-test" not in show and "sk-other" not in show, props["Environment"]
# In no process's argv (grep exits 1 on no match and 2 on a process that has gone, hence the `|| true`) ...
assert ferro.succeed("grep -l -a '[f]ake-pi' /proc/[0-9]*/cmdline || true") != ""  # control: argv is searched
assert ferro.succeed("grep -l -a -e '[s]k-test' -e '[s]k-other' /proc/[0-9]*/cmdline || true") == ""
# ... in the environment of its own Run's Pi and the processes under it (they inherit it), and of no process of
# any other user (a process that has gone before stat reads it is no longer a leak) ...
for hkey, (pid, u) in holders.items():
    rows = ferro.succeed(f"for f in $(grep -l -a 'FERRO_API_KEY=[{hkey[0]}]{hkey[1:]}' /proc/[0-9]*/environ); do echo $f $(stat -c %U $(dirname $f)); done || true")
    rows = [l.split() for l in rows.splitlines()]
    assert f"/proc/{pid}/environ" in [r[0] for r in rows] and {r[1] for r in rows if len(r) == 2} == {u}, (hkey, rows)
# ... and in no file but the two credentials (the Runs' transcripts are the record of what the fake Pi echoed, the
# share is where the keys come from).
files = ferro.succeed("grep -rla -e '[s]k-test' -e '[s]k-other' --exclude-dir=host-secrets --exclude-dir=runs /run /tmp /var /home /state /root /etc || true").split()
assert sorted(files) == sorted(creds), files
