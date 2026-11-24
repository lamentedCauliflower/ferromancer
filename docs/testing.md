# Testing

For contributors changing Ferromancer itself. Run the cheapest tier that covers the change, then the next one up. Times are rough, on a
16-core machine: the cargo rows with the cache warm, the Nix rows after a change that rebuilds the package, so every check runs.

| Tier | Command | What it catches | Time |
|---|---|---|---|
| Unit tests | `devenv shell -- cargo test -- --skip testgitea::` | the pure logic and the SQL, each test against a throwaway Postgres (`src/testdb.rs`) | ~5 s |
| Scenario tests | `devenv shell -- cargo test testgitea::` | the scheduler, review, Rework, the caps and the delivery flow end to end, against a real Gitea outside any VM (`src/testgitea.rs`) | ~50 s |
| One VM check | `time nix build .#checks.x86_64-linux.<name>` | the whole Ferro in a VM. [`nix/boot-test.nix`](../nix/boot-test.nix) lists the checks and what each covers | 2–5 min |
| Full suite | `time nix flake check -L --keep-going` | all of the above. A line *starting* with `error:` means something failed, whatever the exit code: a passing `-L` log still has Gitea's and the VMs' own `error:` lines | ~6 min |

`devenv shell -- cargo test` is both cargo tiers together (~53 s), and the `cargo-test` flake check is the same two tiers in the Nix sandbox where
the guest's own Gitea and Postgres are (about 70 s, a no-op once built).

- A change to the scheduler, review, Rework, the caps or the delivery flow is covered by the scenario tier: run it before a VM check.
- Nix skips a check it has already built; `nix build --rebuild` runs it again (the VM driver prints `(finished: run the VM test script, in N seconds)`).
  A new, untracked file is invisible to the flake until `git add -N`.
- `cargo-test` is the one check `--rebuild` cannot re-run cleanly: it exits 1 whichever way the tests went, at its output tarball, which is not
  bit-for-bit reproducible (`error: derivation ... may not be deterministic: output ... differs`) after the tests ran green. Rerun it with
  `devenv shell -- cargo test`, or `nix build -L --rebuild .#checks.x86_64-linux.cargo-test` and read the tests' own `test result:` lines in that log.
