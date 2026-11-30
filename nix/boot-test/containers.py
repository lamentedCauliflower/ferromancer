# Runs can use rootless Podman and compose, offline: a Run builds an image and runs a two-service stack that publishes 8080,
# two concurrent Runs do the same on the same port, and the next Runs on the same pool users find nothing of it.
up()
in_ns = lambda u, cmd: f"nsenter -t $(pgrep -u {u} fake-pi) -U -n --preserve-credentials -- {cmd}"
succeeded = lambda n: f"test $({psql} \"select count(*) from runs where state = 'succeeded'\") = {n}"
for n in (1, 2):  # the second pair runs on the same two pool users, after the first pair is gone
    ferro.succeed("touch /run/hold")  # keeps the Runs alive, so that their stacks are up at the same time
    ferro.succeed(f"({start('dev')} & {start('rev')} & wait)")
    for u in ["pool1", "pool2"]:
        ferro.wait_until_succeeds(in_ns(u, "curl -sf -m 3 http://127.0.0.1:8080/") + f" | grep -qx {u}")  # each Run's own 8080
    ferro.succeed("rm /run/hold")
    ferro.wait_until_succeeds(succeeded(2 * n))
    users = set()
    for rid, user in [r.split("|") for r in ferro.succeed(f"{psql} \"select id, workspace_user from runs where state = 'succeeded' order by id offset {2 * n - 2}\"").splitlines()]:
        out = tool_out(rid)
        assert out[0].splitlines() == [
            "before=0 0",  # no container or image of the Run before it
            f"web={user}", f"probe={user}",  # the published port, and the second service reaching the first by name
            "running=ferro-probe-1 ferro-web-1 ",
            "outside=hello-internet", "fakehost=refused",  # a container goes out through the Run's pasta, and the firewall still drops the blocked address
            "hub=hello-hub",  # pulled through the cache; the second pair finds Docker Hub gone
        ], out
        users.add(user)
    assert users == {"pool1", "pool2"}, users
    for u in ["pool1", "pool2"]:
        ferro.succeed(f"test ! -e /state/workspaces/{u} && test ! -e /run/{u}")  # wiped at the end
        ferro.fail(f"pgrep -u {u}")  # podman, its service and the containers went with the unit
    ferro.fail("grep -q /run/pool /proc/mounts")  # none of the Run's mounts is left in the guest
    ferro.succeed("systemctl stop fake-docker-hub")  # what follows pulls from the cache alone

# The Run timeout with a stack up (`timer` has 60 s here): the unit's whole cgroup is killed within seconds of it, not after Podman's or
# the container's own 90 s stop timeout (the containers ignore SIGTERM), and nothing of the Run's containers, processes or mounts is left.
ferro.succeed("touch /run/hold")
ferro.succeed(start("timer"))
ferro.wait_until_succeeds(f"test $({psql} \"select count(*) from runs where agent = 'timer' and state = 'running'\") = 1")
user = sql("select workspace_user from runs where agent = 'timer'")
ferro.wait_until_succeeds(in_ns(user, "curl -sf -m 3 http://127.0.0.1:8080/") + f" | grep -qx {user}")
ferro.succeed(f"pgrep -u {user} -x httpd")  # control: the containers' processes are the pool user's
assert int(sql("select extract(epoch from now() - started_at) from runs where agent = 'timer'").split(".")[0]) < 55, "the stack came up too late for the timeout"
ferro.wait_until_succeeds(f"{psql} \"select state || ':' || exit_reason from runs where agent = 'timer'\" | grep -qx 'timed_out:run timeout of 60s'")
late = float(sql("select extract(epoch from ended_at - started_at) - 60 from runs where agent = 'timer'"))
print(f"timeout kill took {late:.1f}s past the limit")
assert 0 <= late < 15, late
ferro.fail(f"pgrep -u {user}")
ferro.fail("pgrep -x 'conmon|httpd|podman'")
ferro.fail("grep -q /run/pool /proc/mounts")
ferro.succeed(f"test ! -e /state/workspaces/{user} && test ! -e /run/{user}")
ferro.fail("systemctl list-units --plain --no-legend 'ferro-run-*' | grep -q .")
