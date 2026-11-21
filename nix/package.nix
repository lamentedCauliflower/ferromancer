{ lib, rustPlatform, callPackage, postgresql }:
rustPlatform.buildRustPackage {
  pname = "ferromancer";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ./..;
    fileset = lib.fileset.unions [ ../Cargo.toml ../Cargo.lock ../src ../tests ../migrations ];
  };
  cargoLock.lockFile = ../Cargo.lock;
  nativeCheckInputs = [ postgresql ]; # the tests that need real SQL start a throwaway server (src/testdb.rs)
  passthru.web = callPackage ./web.nix { }; # the guest points FERRO_WEB at it
  meta.mainProgram = "ferromancer";
}
