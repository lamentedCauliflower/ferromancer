# The web UI as static assets. npm deps are fetched into a fixed-output derivation; the build itself is offline.
# After changing web/package-lock.json, set npmDepsHash to "sha256-vI2Fp8rgsdTmjYcTo9jmkw2tja51BGdm8z5G/jr1fm8=", build, and paste the hash Nix reports.
{ lib, buildNpmPackage }:
buildNpmPackage {
  pname = "ferromancer-web";
  version = "0.1.0";
  src = lib.fileset.toSource {
    root = ../web;
    fileset = lib.fileset.unions [ ../web/package.json ../web/package-lock.json ../web/index.html ../web/vite.config.js ../web/src ];
  };
  npmDepsHash = "sha256-vI2Fp8rgsdTmjYcTo9jmkw2tja51BGdm8z5G/jr1fm8=";
  installPhase = "cp -r dist $out";
}
