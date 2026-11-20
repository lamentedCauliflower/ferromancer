# Gitea's official CLI (`gt`, v2.0.0) for the Runs' Agents (ticket 89). Not nixpkgs' `gt`, an unrelated USB gadget tool:
# this package is only installed by its own name, `gitea-cli`, so that one is never on a Run's PATH.
{ lib, buildGoModule, fetchFromGitea }:
buildGoModule rec {
  pname = "gitea-cli";
  version = "2.0.0";
  src = fetchFromGitea {
    domain = "gitea.com";
    owner = "gitea";
    repo = "cli";
    rev = "v${version}";
    hash = "sha256-htPrx0siz8G6Gt0wkoa9ACDSs+lQVWV731uzZtU43sw=";
  };
  vendorHash = "sha256-FqgHOt/gLPxE+A31sIqJKwNsiXpfmi/IPP+JHFG0/HY=";
  subPackages = [ "cmd/gt" ];
  ldflags = [ "-s" "-w" "-X gitea.dev/cli/internal/version.Version=${version}" ];
  doCheck = false; # upstream's tests want a git checkout and a keyring
  meta.mainProgram = "gt";
}
