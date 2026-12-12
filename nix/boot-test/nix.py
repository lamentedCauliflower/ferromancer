# Nix in a Run (ticket 21), offline: the Run is an unprivileged user on the guest's nix-daemon, not a trusted one, with the daemon-wide
# substituters; a second Run of the same repository reuses what the first built; a build cannot reach the guest's services.
# Root using Nix directly, with no daemon (ticket 103): the database it writes to is the one on the store volume, and the GC takes what it built.
# devenv and the GC beside a live Run are `nix-devenv`'s (ticket 118). Not proven here: the real substituters (no internet).
up()
ferro.succeed(f"echo {outside_ip} > /run/nix-outside")
run, finished = nix_run, nix_finished  # shared with nix-devenv (prelude.py)


# Two Runs of the same repository: the second reuses what the first built.
first = dict(l.split("=", 1) for l in finished(run("build")))
second = dict(l.split("=", 1) for l in finished(run("build")))
print(first, second)
assert first["user"].startswith("pool") and first["remote"] == "daemon", first  # the pool user, and the daemon, not the store directly
assert first["initdb"] == "ok", first  # Postgres starts in a Run (devenv's services.postgres): initdb refuses root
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
assert fod["http://outside.test:8000/"] == "fetched", fod  # its name resolves too: the build user reaches the resolver's port 53 though the resolver is in a private range (ticket 136)
assert fod["http://127.0.0.1:8080/"].startswith("failed with exit code"), fod  # not "hash mismatch": nothing was fetched
assert fod["http://127.0.0.1:3000/api/healthz"].startswith("failed with exit code"), fod

# A GC with the guest still up takes what no Run holds: the finished Run's build (`out`), and not the guest's own system. Ticket 103 had this, with the
# guest up; ticket 118's split left the `out` check after the restart, where a root on tmpfs is already gone, on a path root's own build had made (135).
ferro.succeed("systemctl start nix-gc")
ferro.fail(f"nix-store --check-validity {out}")  # collected: no Run holds it
ferro.succeed("nix-store --check-validity /run/current-system")

# Root using Nix directly, with no daemon: it writes the store and the database the guest runs on. The node's store overlay and database are on a
# disk, as the microVM's are, so both outlive a restart; and the GC started by hand then takes what nothing roots. Root's build is the Run's sample
# under a name of its own, so it is a path of its own: the Run's is valid already, and root has to build.
assert ferro.succeed('echo "x${NIX_REMOTE:-}"').strip() == "x"  # the local store, not the daemon
rooted = ferro.succeed(f"nix build -f {nix_sample}/default.nix --argstr name ferro-sample-root --no-link --print-out-paths").strip()
assert rooted != out, (rooted, out)  # a build of root's own, not the Run's path found valid
ferro.succeed(f"nix-store --check-validity {rooted}")
ferro.shutdown()
ferro.start()
ferro.succeed(f"nix-store --check-validity {rooted}")  # still in the store, still in the database
ferro.succeed(f"test -s {rooted}")
ferro.succeed("systemctl start nix-gc")
ferro.fail(f"nix-store --check-validity {rooted}")
ferro.succeed("nix-store --check-validity /run/current-system")
