{ pkgs, ... }:
{
  languages.rust.enable = true;
  languages.javascript = { enable = true; npm.enable = true; }; # web/
  # postgresql and gitea: `cargo test` starts a throwaway server and a real Gitea outside a VM (src/testdb.rs, src/testgitea.rs).
  # ponytail: nix/gitea.nix applied to devenv's own nixpkgs, so devenv's Gitea can drift from the guest's; only the `cargo-test` check
  # (nix/package.nix) runs the guest's exact package. Pinning devenv's to the guest's would copy nixpkgs' pin into this file.
  packages = [ pkgs.nixfmt pkgs.git pkgs.postgresql pkgs.curl (pkgs.callPackage ./nix/gitea.nix { }) ];
}
