# The shared Rust build cache: a crate one Run compiled is a cache hit in another Run, on another pool user, although each builds into a target
# directory of its own; the cache is the pool's group's to write, whatever a Run's umask.
up()
assert ferro.succeed("stat -c '%a %G' /state/workspaces/sccache").strip() == "2770 ferro-pool"
ferro.succeed("touch /run/hold")  # both Runs held, so the second gets the other pool user


def built(rid):
    user = sql(f"select workspace_user from runs where id = {rid}")
    ferro.wait_until_succeeds(f"test -e /state/workspaces/{user}/home/built", timeout=300)
    return user


ferro.succeed(start("dev"))
first = built(1)
ferro.succeed(start("dev"))
second = built(2)
assert first != second, (first, second)
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"{psql} \"select count(*) from runs where id in (1, 2) and state = 'succeeded'\" | grep -qx 2")
out = [tool_out(r)[0].splitlines() for r in (1, 2)]
print(out)
assert out[0][0] == out[1][0] == "env=/cargo sccache /state/workspaces/sccache", out
assert out[0][-1] == "hits=0 misses=1", out
assert out[1][-1] == "hits=1 misses=0", out
