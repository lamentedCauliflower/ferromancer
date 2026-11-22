# Built with crane: the dependencies are their own derivation (`buildDepsOnly`), rebuilt only when Cargo.lock or the
# dependency set in Cargo.toml changes, so a change to a `.rs` file only compiles this crate. The unit tests are the
# `cargo-test` flake check, not a check phase here: a VM check never waits for them.
{ lib, craneLib, callPackage, postgresql }:
let
  # The package's own source. No test files (`src/pi.rs` reads its fixture only under `#[cfg(test)]`), so editing a
  # test leaves the package's out path alone; `tests/fixtures` stays because the shipped `fake-pi` embeds it.
  source = fileset: lib.fileset.toSource { root = ./..; fileset = lib.fileset.unions fileset; };
  common = {
    pname = "ferromancer";
    version = "0.1.0";
    src = source [ ../Cargo.toml ../Cargo.lock ../src ../migrations ../tests/fixtures ];
  };
  # Every dependency's artifacts, from a dummy source: a change under src/ does not move it.
  cargoArtifacts = craneLib.buildDepsOnly common;
in
craneLib.buildPackage (common // {
  inherit cargoArtifacts;
  doCheck = false;
  passthru = {
    web = callPackage ./web.nix { }; # the guest points FERRO_WEB at it
    # The whole test suite against the same cached dependencies; its source needs tests/ too.
    cargoTest = craneLib.cargoTest (common // {
      inherit cargoArtifacts;
      src = source [ ../Cargo.toml ../Cargo.lock ../src ../tests ../migrations ];
      nativeCheckInputs = [ postgresql ]; # the tests that need real SQL start a throwaway server (src/testdb.rs)
    });
  };
  meta.mainProgram = "ferromancer";
})
