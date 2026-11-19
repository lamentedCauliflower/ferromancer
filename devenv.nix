{ pkgs, ... }:
{
  languages.rust.enable = true;
  packages = [ pkgs.nixfmt pkgs.git ];
}
