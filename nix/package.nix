{ lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "ferromancer";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ./..;
    fileset = lib.fileset.unions [ ../Cargo.toml ../Cargo.lock ../src ../tests ../migrations ];
  };
  cargoLock.lockFile = ../Cargo.lock;
  meta.mainProgram = "ferromancer";
}
