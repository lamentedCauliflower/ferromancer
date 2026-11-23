# 111: Rust dependencies cached between Nix builds

**What to build:** Every VM check runs the Ferromancer package, so every change to a `.rs` file rebuilds the package before any check can start. Today that rebuild takes 66 s, because `rustPlatform.buildRustPackage` (`nix/package.nix`) compiles every dependency (axum, tokio, sqlx, reqwest, …) from scratch in release mode (45 s) and then builds and runs the tests in its check phase (another ~17 s). Build the package with crane instead, so the dependencies are their own derivation, rebuilt only when `Cargo.lock` changes, and the package only compiles this crate. Move `cargo test` out of the package into its own flake check, so the VM checks never wait for the unit tests and a change to a test alone does not change the package (and so re-runs no VM check). Found benchmarking the test loop (tickets 110–120).

**Blocked by:** None (can start immediately)

**Status:** done

- [x] The flake has a `crane` input (`github:ipetkov/crane`), locked in `flake.lock`; the package is built with crane from a separate dependencies-only derivation (`buildDepsOnly`) whose store path does not move when only files under `src/` change
- [x] The package no longer runs the tests (no check phase), keeps its `passthru.web`, its `meta.mainProgram` and its attribute path (`packages.x86_64-linux.default`, which `nix/boot-test.nix` and the host module use), and still ships both binaries (`ferromancer` and `fake-pi`)
- [x] A new flake check, `cargo-test`, runs the whole test suite (`cargo test`, with Postgres on the path for `src/testdb.rs`) against the same cached dependencies, and passes
- [x] The package's source no longer includes `tests/` unless something outside the tests needs it: editing only a file under `tests/` leaves the package's out path unchanged (show the two `nix eval --raw .#packages.x86_64-linux.default.outPath` results)
- [x] After a one-line change to a `.rs` file under `src/`, `nix build .#default` takes at most 20 s (baseline 66 s); report the time, and that the dependencies derivation was not rebuilt
- [x] `nix flake check` passes (every VM check runs the new package)

## Notes

- Baseline 2026-11-22, 16 cores, at `74f8fca`: after appending one comment line to `src/main.rs`, `nix build .#default` took 66.05 s: `Finished release profile ... in 45.12s` (build phase, all dependencies), then the check phase's own `Finished release profile ... in 10.24s` and 6.53 s of lib tests.
- In the full suite (`nix flake check` after a one-line `.rs` change, 694 s), nothing could start for the first 105 s: 52 s of evaluation, then this 53 s package build, all on the critical path.
- `src/pi.rs`'s test module reads `tests/fixtures/subagent-tool-execution-end.json` with `include_str!`, so the `cargo-test` check's source needs `tests/` (the package's does not, since that module is `#[cfg(test)]`). `tests/pi_rpc.rs` runs the `fake-pi` binary via `CARGO_BIN_EXE_fake-pi`, which `cargo test` builds itself.
- How to measure: in a scratch `git worktree` of `main` (so a dirty tree is not yours), append a comment to `src/main.rs` and `time nix build .#default --no-link -L`; then build `.#checks.x86_64-linux.cargo-test`.
- Done with crane (`nix/package.nix`): `buildDepsOnly` once (source: Cargo.toml, Cargo.lock, src, migrations, tests/fixtures), then `buildPackage` with `doCheck = false` off those artifacts, and `passthru.cargoTest` as the `cargo-test` flake check from the same artifacts plus `tests/` and `postgresql`.
- `tests/fixtures` stays in the package's source: the shipped `fake-pi` (`src/bin/fake-pi.rs:104`) `include_str!`s the sample at compile time, so it is not test-only. Editing `tests/pi_rpc.rs` leaves the package alone; editing a fixture rebuilds it, as it must.
- Measured 2026-11-22, 16 cores: `nix flake lock` added only the `crane` node (+16 lines in `flake.lock`); `nix flake check --no-build` passes.
- Package out path before and after editing `tests/pi_rpc.rs` in a scratch worktree: both `/nix/store/jvfn3w2028w3varnzyngzvjirgbnkky9-ferromancer-0.1.0`.
- One-line comment appended to `src/main.rs`: `nix build --no-link -L .#default` took 19.72 s, a second such change 18.63 s (build phase `Finished release profile in 15.32s` / `14.58s`, baseline 66.05 s). The dependencies derivation `/nix/store/8w46r80v5hcj1109a9n1kph3401p531d-ferromancer-deps-0.1.0` is the same before and after (the log only decompresses its `target.tar.zst`), so it was not rebuilt.
- `.#default` builds `bin/ferromancer` and `bin/fake-pi`; `.#checks.x86_64-linux.cargo-test` passes 47 lib tests and 6 `tests/pi_rpc.rs` tests; `devenv shell -- cargo test -q` passes.
- The VM checks `boot`, `runs` and `web` build and pass with the new package (`runs`' script took 288 s).
