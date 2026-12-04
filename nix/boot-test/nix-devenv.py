# devenv in a Run (ticket 21), offline: `devenv shell -- <cmd>` and `devenv test` against inputs in the store (devenv would fetch nixpkgs and its
# own modules from GitHub), and the GC beside a Run that sits in a `devenv shell`: it collects what nothing holds and spares what the Run holds, by
# the links in the Workspace, which the root GC follows, and the shell's processes. The Run goes on and still has its profile.
# A later Run, in another Workspace, then finds that profile where the first left it (ticket 118). Nix in a Run itself, and root with no daemon, are
# `nix`'s.
up()
run, finished = nix_run, nix_finished  # shared with nix (prelude.py)


# Something in the store that nothing holds, for the GC to take while the Run sits in its shell.
unheld = ferro.succeed(f"nix build -f {nix_sample}/default.nix --no-link --print-out-paths").strip()
ferro.succeed(f"nix-store --check-validity {unheld}")

held = run("devenv", hold=True)
# Until it is in its shell (the marker), or has ended; a queued Run is neither, so the GC cannot start before the shell exists.
ferro.wait_until_succeeds(f"ls /state/workspaces/pool*/home/in-shell || {psql} \"select ended_at is not null from runs where id = {held}\" | grep -qx t", timeout=900)
if ferro.execute("ls /state/workspaces/pool*/home/in-shell")[0] != 0:
    finished(held)  # it ended without reaching the shell: print why
    raise AssertionError("the Run never got into `devenv shell`")
user = sql(f"select workspace_user from runs where id = {held}")
home = f"/state/workspaces/{user}/home/repo"
profile = ferro.succeed(f"readlink -f {home}/.devenv/gc/shell").strip()
roots = ferro.succeed("nix-store --gc --print-roots")
assert f'"{home}/.devenv/gc/shell" -> {profile}' in roots, roots  # held by the link, not only by its processes
ferro.succeed("systemctl start nix-gc")
ferro.succeed(f"nix-store --check-validity {profile}")
ferro.fail(f"nix-store --check-validity {unheld}")  # collected: no Run holds it
ferro.succeed("nix-store --check-validity /run/current-system")
ferro.succeed("rm /run/hold")
dv = dict(l.split("=", 1) for l in finished(held) if "=" in l)
print(dv)
assert dv["shell"] == "Hello, world!" and dv["test"] == "0 Hello, world!", dv
assert dv["profile"] == profile and dv["after"] == "Hello, world!", dv  # still there, and still works, after the GC

# A later Run of the same repository, in another Workspace, finds the profile where the first left it (that Workspace is gone, and so its links, but
# no GC ran since). Nix builds a path only when it is not valid, so a path whose registration time is the one the first Run printed was not rebuilt, with
# no `devenv` evaluation to prove it (the earlier form ran `devenv shell` again, and paid 82 s for a second evaluation of nixpkgs to learn the same thing).
# The Run itself checks that the path is valid; the path it echoes back is the one this check handed it, so only the registration time proves anything.
ferro.succeed(f"test ! -e /state/workspaces/{user}")
ferro.succeed(f"echo {profile} > /run/nix-profile")
again = dict(l.split("=", 1) for l in finished(run("reuse")) if "=" in l)
print(again)
assert again["reg"] == dv["reg"], (again, dv)  # reused, not rebuilt
ferro.succeed(f"nix-store --check-validity {profile}")

# A repository with no `devenv.nix`, and a Run that wrote its own a directory above the clone (the `implement` skill's routine): `devenv shell --` and
# `devenv test` run inside the clone use it, devenv's files land above the clone, and the clone (its exclude file, its files, `git status`) is as it was.
above = dict(l.split("=", 1) for l in finished(run("above")) if "=" in l)
print(above)
assert above["bare"] == "none", above  # the Workspace lacks the toolchain
assert above["shell"] == "Hello, world!" and above["test"] == "0", above
assert above["above"] == ".devenv devenv.lock ", above
assert above["exclude"] == "same" and above["files"] == "README " and above["status"] == "[]", above

# With every Run gone nothing holds the profile, and the GC takes it, and the guest's own system stays.
ferro.succeed("systemctl start nix-gc")
ferro.fail(f"nix-store --check-validity {profile}")
ferro.succeed("nix-store --check-validity /run/current-system")
