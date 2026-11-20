# Workspaces are on the state volume's disk, not in RAM: a Run writes more than /run's tmpfs could hold and builds an image of
# about 1 GB in many files, some owned by subuids; the Run succeeds, the Workspace is wiped completely (however long that takes: the
# wipe is the root helper's, not the unit's, which would be cut off after 5 s), and the next Run on that pool user starts empty.
up()
ferro.succeed("touch /run/hold")
ferro.succeed(start("dev"))
user = sql("select workspace_user from runs where id = 1")
ws = f"/state/workspaces/{user}"
ferro.wait_until_succeeds(f"test -e {ws}/home/built", timeout=600)
print(ferro.succeed(f"df -m /run /state; du -sm {ws}/home {ws}/containers /run/{user}"))
assert int(ferro.succeed(f"du -sm {ws} | cut -f1")) > 1000  # about 1 GB on disk
assert int(ferro.succeed(f"find {ws} -type f | wc -l")) > 1000  # in many files
assert int(ferro.succeed(f"find {ws} -uid +65535 | wc -l")) > 1000  # owned by subuids, and not the pool user's
assert int(ferro.succeed(f"du -sm /run/{user} | cut -f1")) < 50  # none of it in RAM
assert ferro.succeed(f"stat -c '%a %U' {ws}") == "700 " + user + "\n"  # the others cannot read it
ferro.fail("sudo -u pool%s ls %s" % (1 if user == "pool2" else 2, ws))
ferro.succeed("rm /run/hold")
t0 = float(ferro.succeed("date +%s.%N"))
ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = 1\" | grep -qx succeeded")
ferro.succeed(f"test ! -e {ws}")  # all of it, whatever the unit's stop timeout
print(f"the Run ended and its {ws} was wiped {float(ferro.succeed('date +%s.%N')) - t0:.1f}s after the hold was released")
out = tool_out(1)
assert out[0].splitlines()[0] == "before=0 0", out
assert out[0].splitlines()[1].startswith("big=") and int(out[0].splitlines()[1].split()[0][4:]) > int(out[0].splitlines()[1].split("run=")[1]), out  # more than /run holds
assert out[0].splitlines()[2] == "images=1", out

# The next Run on that pool user finds an empty home and no images. (The fake Pi stops after its first line when /run/light exists.)
ferro.succeed("touch /run/light")
ferro.succeed(start("dev"))
ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = 2\" | grep -qx succeeded")
assert sql("select workspace_user from runs where id = 2") == user
assert tool_out(2)[0].splitlines() == ["before=0 0"], tool_out(2)
ferro.succeed(f"test ! -e {ws}")

# What a crash left is removed at boot (and a Workspace's mere leftovers are what a Run's first wipe is for).
ferro.succeed(f"mkdir -p {ws}/containers && touch {ws}/containers/x && systemd-tmpfiles --create --remove")
ferro.succeed(f"test ! -e {ws}")
