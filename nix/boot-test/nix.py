# Nix and devenv in a Run (ticket 21), offline: the Run is an unprivileged user on the guest's nix-daemon, not a trusted one, with the
# daemon-wide substituters; a second Run of the same repository reuses what the first built; a GC meanwhile spares what a live Run holds
# (its devenv profile, by the links in the Workspace) and takes what nothing holds; a build cannot reach the guest's services.
# Root using Nix directly, with no daemon (ticket 103): the database it writes to is the one on the store volume, and the GC takes what it built.
# Not proven here: the real substituters (no internet).
up()
ferro.succeed(f"echo {outside_ip} > /run/nix-outside")
done_runs = 0


def run(mode, hold=False):
    """One Run of the fake Pi in `mode`; with `hold` it stays up until /run/hold goes. Returns (Run id, its output lines)."""
    global done_runs
    ferro.succeed(f"echo {mode} > /run/nix-mode; rm -f /run/hold" + ("; touch /run/hold" if hold else ""))
    ferro.succeed(start("dev"))
    done_runs += 1
    return done_runs


def finished(rid):
    ferro.wait_until_succeeds(f"{psql} \"select state from runs where id = {rid}\" | grep -qx succeeded", timeout=900)
    lines = tool_out(rid)[0].splitlines()
    print(f"Run {rid}:", *lines, sep="\n  ")
    return lines


# Two Runs of the same repository: the second reuses what the first built.
first = dict(l.split("=", 1) for l in finished(run("build")))
second = dict(l.split("=", 1) for l in finished(run("build")))
print(first, second)
assert first["user"] in ("root",) and first["remote"] == "daemon", first  # uid 0 of its own user namespace, and the daemon, not the store directly
assert first["trusted"] == "0" and first["trusted-users"] == "root", first  # the pool users are not trusted
assert first["substituters"].split() == ["https://devenv.cachix.org", "https://cache.nixos.org/"] or sorted(first["substituters"].split()) == ["https://cache.nixos.org/", "https://devenv.cachix.org"], first
assert "devenv.cachix.org-1:w1cLUi8dv3hnoSPGAuibQv+f9TZLr6cv/Hm9XgU50cw=" in first["keys"].split() and "cache.nixos.org-1:" in first["keys"], first
assert first["ignored"] == "1", first  # the daemon refuses a setting only a trusted user may make
assert first["builds"] == "1" and second["builds"] == "0", (first, second)  # built once, then reused
assert (first["out"], first["reg"], first["content"]) == (second["out"], second["reg"], second["content"]), (first, second)
assert ferro.succeed("nix config show sandbox").strip() == "true"
out = first["out"]
ferro.succeed(f"nix-store --check-validity {out}")  # in the daemon's database, in the store the Run shared

# Fixed-output builds run in the guest's network namespace: they reach the outside node, but not the guest's own services (the backend,
# Gitea), whose loopback a Run itself is kept off by its namespace (and Gitea by `-T`). The control: another unprivileged user reaches the backend.
ferro.succeed("curl -sf -m 5 http://127.0.0.1:8080/ >/dev/null")
ferro.succeed("sudo -u nobody curl -sf -m 5 -o /dev/null http://127.0.0.1:8080/")
ferro.fail("sudo -u nixbld1 curl -sf -m 5 -o /dev/null http://127.0.0.1:8080/")
fod = dict(l.rsplit("=", 1) for l in finished(run("fod")))
print(fod)
assert fod[f"http://{outside_ip}:8000/"] == "fetched", fod
assert fod["http://127.0.0.1:8080/"].startswith("failed with exit code"), fod  # not "hash mismatch": nothing was fetched
assert fod["http://127.0.0.1:3000/api/healthz"].startswith("failed with exit code"), fod

# devenv: `devenv shell -- <cmd>` and `devenv test` against inputs in the store (devenv would fetch nixpkgs and its own modules from GitHub). A GC
# while a Run sits in a `devenv shell` collects what nothing holds (the first Run's build) and spares what it does: the profile is held by
# the links in the Workspace, which the root GC follows, and the shell's processes. The Run goes on and still has its profile.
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
ferro.fail(f"nix-store --check-validity {out}")  # collected: no Run holds it
ferro.succeed("nix-store --check-validity /run/current-system")
ferro.succeed("rm /run/hold")
dv = dict(l.split("=", 1) for l in finished(held) if "=" in l)
print(dv)
assert dv["shell"] == "Hello, world!" and dv["test"] == "0 Hello, world!", dv
assert dv["profile"] == profile and dv["after"] == "Hello, world!", dv  # still there, and still works, after the GC

# A second Run of the same repository finds the profile where the first left it (its Workspace is gone, and so are its links, but no GC ran since).
ferro.succeed(f"test ! -e /state/workspaces/{user}")
again = dict(l.split("=", 1) for l in finished(run("devenv")) if "=" in l)
print(again)
assert (again["profile"], again["reg"]) == (dv["profile"], dv["reg"]), (again, dv)  # reused, not rebuilt
ferro.succeed(f"nix-store --check-validity {profile}")

# With every Run gone nothing holds the profile, and the GC takes it, and the guest's own system stays.
ferro.succeed("systemctl start nix-gc")
ferro.fail(f"nix-store --check-validity {profile}")
ferro.succeed("nix-store --check-validity /run/current-system")

# Root using Nix directly, with no daemon: it writes the store and the database the guest runs on. The node's store overlay and database are on a
# disk, as the microVM's are, so both outlive a restart; and the GC started by hand then takes what nothing roots.
assert ferro.succeed('echo "x${NIX_REMOTE:-}"').strip() == "x"  # the local store, not the daemon
rooted = ferro.succeed(f"nix build -f {nix_sample}/default.nix --no-link --print-out-paths").strip()
ferro.succeed(f"nix-store --check-validity {rooted}")
ferro.shutdown()
ferro.start()
ferro.succeed(f"nix-store --check-validity {rooted}")  # still in the store, still in the database
ferro.succeed(f"test -s {rooted}")
ferro.succeed("systemctl start nix-gc")
ferro.fail(f"nix-store --check-validity {rooted}")
ferro.succeed("nix-store --check-validity /run/current-system")
