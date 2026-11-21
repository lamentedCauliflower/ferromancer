# Gitea's official CLI (`gt`, v2.0.0) for the Runs' Agents (ticket 89). Not nixpkgs' `gt`, an unrelated USB gadget tool:
# this package is only installed by its own name, `gitea-cli`, so that one is never on a Run's PATH.
{ lib, buildGoModule, fetchzip }:
buildGoModule rec {
  pname = "gitea-cli";
  version = "2.0.0";
  # gitea.com answers 403 to the /archive/ URL fetchFromGitea builds (ticket 106); its API archive serves
  # the same tree, so fetchzip keeps the same unpacked hash without a warm store.
  src = fetchzip {
    url = "https://gitea.com/api/v1/repos/gitea/cli/archive/v${version}.tar.gz";
    hash = "sha256-htPrx0siz8G6Gt0wkoa9ACDSs+lQVWV731uzZtU43sw=";
  };
  vendorHash = "sha256-FqgHOt/gLPxE+A31sIqJKwNsiXpfmi/IPP+JHFG0/HY=";
  subPackages = [ "cmd/gt" ];
  ldflags = [ "-s" "-w" "-X gitea.dev/cli/internal/version.Version=${version}" ];
  doCheck = false; # upstream's tests want a git checkout and a keyring
  meta.mainProgram = "gt";
}
