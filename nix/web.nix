# The web UI as static assets. npm deps are fetched into a fixed-output derivation; the build itself is offline.
# After changing web/package-lock.json, set npmDepsHash to "sha256-Pmt+iV4zl60feZTnx53UwAN2HVvWhQJLW9V09WB8cws=", build, and paste the hash Nix reports.
{ lib, buildNpmPackage }:
buildNpmPackage {
  pname = "ferromancer-web";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../web;
    fileset = lib.fileset.unions [ ../web/package.json ../web/package-lock.json ../web/index.html ../web/vite.config.js ../web/src ];
  };
  npmDepsHash = "sha256-Pmt+iV4zl60feZTnx53UwAN2HVvWhQJLW9V09WB8cws=";
  installPhase = "cp -r dist $out";
}
