# 111: Rust dependencies cached between Nix builds

**What to build:** Every VM check runs the Ferromancer package, so every change to a `.rs` file rebuilds the package before any check can start. Today that rebuild takes 66 s, because `rustPlatform.buildRustPackage` (`nix/package.nix`) compiles every dependency (axum, tokio, sqlx, reqwest, …) from scratch in release mode (45 s) and then builds and runs the tests in its check phase (another ~17 s). Build the package with crane instead, so the dependencies are their own derivation, rebuilt only when `Cargo.lock` changes, and the package only compiles this crate. Move `cargo test` out of the package into its own flake check, so the VM checks never wait for the unit tests and a change to a test alone does not change the package (and so re-runs no VM check). Found benchmarking the test loop (tickets 110–120).

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The flake has a `crane` input (`github:ipetkov/crane`), locked in `flake.lock`; the package is built with crane from a separate dependencies-only derivation (`buildDepsOnly`) whose store path does not move when only files under `src/` change
- [ ] The package no longer runs the tests (no check phase), keeps its `passthru.web`, its `meta.mainProgram` and its attribute path (`packages.x86_64-linux.default`, which `nix/boot-test.nix` and the host module use), and still ships both binaries (`ferromancer` and `fake-pi`)
- [ ] A new flake check, `cargo-test`, runs the whole test suite (`cargo test`, with Postgres on the path for `src/testdb.rs`) against the same cached dependencies, and passes
- [ ] The package's source no longer includes `tests/` unless something outside the tests needs it: editing only a file under `tests/` leaves the package's out path unchanged (show the two `nix eval --raw .#packages.x86_64-linux.default.outPath` results)
- [ ] After a one-line change to a `.rs` file under `src/`, `nix build .#default` takes at most 20 s (baseline 66 s); report the time, and that the dependencies derivation was not rebuilt
- [ ] `nix flake check` passes (every VM check runs the new package)

## Notes

- Baseline 2026-11-22, 16 cores, at `74f8fca`: after appending one comment line to `src/main.rs`, `nix build .#default` took 66.05 s: `Finished release profile ... in 45.12s` (build phase, all dependencies), then the check phase's own `Finished release profile ... in 10.24s` and 6.53 s of lib tests.
- In the full suite (`nix flake check` after a one-line `.rs` change, 694 s), nothing could start for the first 105 s: 52 s of evaluation, then this 53 s package build, all on the critical path.
- `src/pi.rs`'s test module reads `tests/fixtures/subagent-tool-execution-end.json` with `include_str!`, so the `cargo-test` check's source needs `tests/` (the package's does not, since that module is `#[cfg(test)]`). `tests/pi_rpc.rs` runs the `fake-pi` binary via `CARGO_BIN_EXE_fake-pi`, which `cargo test` builds itself.
- How to measure: in a scratch `git worktree` of `main` (so a dirty tree is not yours), append a comment to `src/main.rs` and `time nix build .#default --no-link -L`; then build `.#checks.x86_64-linux.cargo-test`.
