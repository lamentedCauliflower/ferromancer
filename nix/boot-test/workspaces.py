# Workspaces are on a volume of their own (a disk, not RAM): a Run writes more than /run's tmpfs could hold and builds an image of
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

# A Run that fills the Workspaces volume gets ENOSPC, and only Runs notice: the state volume (Postgres, Gitea, transcripts) is another disk and keeps working.
assert ferro.succeed("findmnt -no SOURCE /state").strip() != ferro.succeed("findmnt -no SOURCE /state/workspaces").strip()
ferro.succeed("rm /run/light; touch /run/hold /run/fill")
ferro.succeed(start("dev"))
user = sql("select workspace_user from runs where id = 3")
ferro.wait_until_succeeds("grep -q 'No space left on device' /state/ferromancer/runs/3.jsonl", timeout=300)
assert int(ferro.succeed("df -m --output=avail /state/workspaces | tail -1")) < 5  # full (what is left is the root-reserved few)
assert int(ferro.succeed("df -m --output=avail /state | tail -1")) > 500
ferro.succeed(boss("/orgs/ferro/repos", '{"name":"full","auto_init":true,"default_branch":"main"}') + " | grep -q 201")  # Gitea writes (git objects and its database)
ferro.succeed(boss("/repos/ferro/full/issues", '{"title":"still works"}') + " | grep -q 201")
ferro.succeed(start("dev"))  # Postgres writes: the backend records a Run (whether its Workspace still fits is the volume's business)
assert sql("select count(*) from runs where id = 4") == "1"
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"{psql} \"select count(*) from runs where state in ('starting', 'running')\" | grep -qx 0", timeout=120)
assert sql("select state from runs where id = 3") == "succeeded"
ferro.succeed(f"test ! -e /state/workspaces/{user}")
ferro.wait_until_succeeds("test $(df -m --output=avail /state/workspaces | tail -1) -gt 1500")  # the wipe freed it (ext4 gives the blocks back at its next journal commit)

# Later Runs start fine on every pool user, the one that filled the volume included, and find an empty home. (Held, so that two Runs use both users.)
ferro.succeed("rm /run/fill; touch /run/light /run/hold")
ferro.succeed(start("dev"))
ferro.succeed(start("dev"))
assert sql("select string_agg(workspace_user, ' ' order by workspace_user) from runs where id in (5, 6)") == "pool1 pool2"
ferro.succeed("rm /run/hold")
ferro.wait_until_succeeds(f"{psql} \"select count(*) from runs where id in (5, 6) and state = 'succeeded'\" | grep -qx 2")
assert [tool_out(r)[0].splitlines() for r in (5, 6)] == [["before=0 0"]] * 2
