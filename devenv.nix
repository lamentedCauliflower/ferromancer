{ pkgs, ... }:
{
  languages.rust.enable = true;
  languages.javascript = { enable = true; npm.enable = true; }; # web/
  # postgresql and gitea: `cargo test` starts a throwaway server and a real Gitea outside a VM (src/testdb.rs, src/testgitea.rs), whose Runs
  # now play the review flow by the skills' own commands (ticket 124), which need Gitea's CLI, `gt`; and the delivery flow's own script,
  # nix/boot-test/flow-pi.py (ticket 125), which needs Python.
  # ponytail: nix/gitea.nix applied to devenv's own nixpkgs, so devenv's Gitea can drift from the guest's; only the `cargo-test` check
  # (nix/package.nix) runs the guest's exact package. Pinning devenv's to the guest's would copy nixpkgs' pin into this file.
  packages = [ pkgs.nixfmt pkgs.git pkgs.postgresql pkgs.curl pkgs.python3 (pkgs.callPackage ./nix/gitea.nix { }) (pkgs.callPackage ./nix/gitea-cli.nix { }) ];
}
