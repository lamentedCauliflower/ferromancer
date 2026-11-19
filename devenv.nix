{ pkgs, ... }:
{
  languages.rust.enable = true;
  languages.javascript = { enable = true; npm.enable = true; }; # web/
  packages = [ pkgs.nixfmt pkgs.git ];
}
