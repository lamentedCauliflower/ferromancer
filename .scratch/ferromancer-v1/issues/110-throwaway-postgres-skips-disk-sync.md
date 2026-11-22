# 110: Throwaway Postgres skips disk sync

**What to build:** `cargo test` takes 9.6 s warm, and almost all of it is the throwaway Postgres that the SQL tests start (`src/testdb.rs`): `initdb` fsyncs the new cluster to disk, about 4.3 s each on this machine, once per test that calls `testdb::migrated()` (6 of them, in parallel). The server already runs with `fsync=off`; the cluster it starts from is thrown away when the test ends, so syncing it buys nothing. Make `initdb` skip the sync, so the inner loop (`devenv shell -- cargo test`) takes a couple of seconds. The package's check phase runs the same code, so it gets faster too. Found benchmarking the test loop (tickets 110–120).

**Blocked by:** None (can start immediately)

**Status:** done

- [x] The throwaway cluster is created without syncing it to disk (`initdb`'s `-N` / `--no-sync`); nothing else about the server changes (still socket-only in its own temp directory, still removed on drop)
- [x] `devenv shell -- cargo test` passes, all tests, and its warm wall time is reported before and after (baseline 9.6 s; expect about 2–3 s)
- [x] `nix build .#default` still passes (its check phase runs the same tests)

## Notes

- 2026-11-23: added `-N` to the `initdb` args in `src/testdb.rs`; nothing else touched. Warm `/usr/bin/env time -f %e devenv shell -- cargo test -q` (second run): **4.43 s**, lib tests `finished in 3.90s` (was 9.63 s / 9.07 s). `nix build -L --no-link .#default` passes.

- Baseline 2026-11-22, 16 cores, at `74f8fca`: warm `devenv shell -- cargo test` 9.63 s, of which the lib tests report `finished in 9.07s`. One `initdb -A trust -U postgres --no-locale -E UTF8` took 4.26 s; the same with `-N` took 0.47 s.
- Measure with `/usr/bin/env time -f %e devenv shell -- cargo test -q`, run twice and take the second (the first may compile).
