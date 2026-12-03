# Built with crane: the dependencies are their own derivation (`buildDepsOnly`), rebuilt only when Cargo.lock or the
# dependency set in Cargo.toml changes, so a change to a `.rs` file only compiles this crate. The unit tests are the
# `cargo-test` flake check, not a check phase here: a VM check never waits for them.
{ lib, craneLib, callPackage, postgresql, git, curl, procps, python3 }:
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
    # The whole test suite against the same cached dependencies; its source needs tests/ too, and the fake Pi's Task Run steps
    # (nix/boot-test/task-run.sh and the skills it reads) and the delivery flow's own script (nix/boot-test/flow-pi.py and the four skills),
    # which the tests play:
    cargoTest = craneLib.cargoTest (common // {
      inherit cargoArtifacts;
      src = source [ ../Cargo.toml ../Cargo.lock ../src ../tests ../migrations ../nix/boot-test/task-run.sh ../nix/boot-test/flow-pi.py
        ../nix/skills/review ../nix/skills/implement ../nix/skills/resolve ../nix/skills/to-spec ../nix/skills/to-tickets ];
      # postgresql: the tests that need real SQL start a throwaway server (src/testdb.rs); gitea, git and curl: the ones that run
      # the backend against a real Gitea, whose Runs clone, push and comment (src/testgitea.rs); gitea-cli: the review flow's Runs work
      # the skills' own `gt` commands (ticket 124); python3: the delivery flow's Run plays nix/boot-test/flow-pi.py (ticket 125);
      # procps: its `pgrep`, to see that a Run left no process behind.
      nativeCheckInputs = [ postgresql git curl procps python3 (callPackage ./gitea.nix { }) (callPackage ./gitea-cli.nix { }) ];
    });
  };
  meta.mainProgram = "ferromancer";
})
