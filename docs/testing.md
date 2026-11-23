# Testing

For contributors changing Ferromancer itself. Run the cheapest tier that covers the change, then the next one up. Times are on a 16-core machine; the "before" column is ticket 110's
baseline, at `74f8fca`. The two cargo rows are warm second runs of each tier (installed, built, cache warm), not a first run after a change; the
two Nix rows are after a one-line change to `src/main.rs`, which makes a new package, so every check runs.

| Tier | Command | What it catches | Before | After |
|---|---|---|---|---|
| Unit tests | `devenv shell -- cargo test -- --skip testgitea::` | the pure logic and the SQL, each test against a throwaway Postgres (`src/testdb.rs`) | 9.6 s (the whole `cargo test`: there was no scenario tier) | 4.4 s |
| Scenario tests | `devenv shell -- cargo test testgitea::` | the scheduler, review, Rework, the caps and the delivery flow end to end, against a real Gitea outside any VM (`src/testgitea.rs`) | — (in VMs: `sweep`, `review`, `rework-cap`, `caps`, `flow` took 200–350 s each) | 49 s |
| One VM check | `time nix build .#checks.x86_64-linux.<name>` | the whole Ferro in a VM. [`nix/boot-test.nix`](../nix/boot-test.nix) lists the checks and what each covers | 276 s (`boot`, package included) | 150 s (17 s package + 133 s `boot`) |
| Full suite | `time nix flake check -L --keep-going` | all of the above. A line *starting* with `error:` means something failed, whatever the exit code: a passing `-L` log still has Gitea's and the VMs' own `error:` lines | 694 s (11 m 34) | 419 s (7 min) |

`devenv shell -- cargo test` is both cargo tiers together (~53 s), and the `cargo-test` flake check is the same two tiers in the Nix sandbox where
the guest's own Gitea and Postgres are (about 70 s, a no-op once built).

- A change to the scheduler, review, Rework, the caps or the delivery flow is covered by the scenario tier: run it before a VM check.
- Nix skips a check it has already built; `nix build --rebuild` runs it again (the VM driver prints `(finished: run the VM test script, in N seconds)`).
  A new, untracked file is invisible to the flake until `git add -N`.
- `cargo-test` is the one check `--rebuild` cannot re-run cleanly: it exits 1 whichever way the tests went, at its output tarball, which is not
  bit-for-bit reproducible (`error: derivation ... may not be deterministic: output ... differs`) after the tests ran green. Rerun it with
  `devenv shell -- cargo test`, or `nix build -L --rebuild .#checks.x86_64-linux.cargo-test` and read the tests' own `test result:` lines in that log.
