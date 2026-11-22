{ pkgs, ... }:
{
  languages.rust.enable = true;
  languages.javascript = { enable = true; npm.enable = true; }; # web/
  # postgresql and gitea: `cargo test` starts a throwaway server and a real Gitea outside a VM (src/testdb.rs, src/testgitea.rs).
  packages = [ pkgs.nixfmt pkgs.git pkgs.postgresql pkgs.curl (pkgs.callPackage ./nix/gitea.nix { }) ];
}
