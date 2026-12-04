# Nix

The Nix under any repository: a flake, a module, a package, an overlay, the expressions in a `devenv.nix`. At the Ferro that is Nix 2.35 with flakes on, and nixpkgs 26.11 (`nixos-unstable`). devenv's own features stay on [devenv.md](devenv.md).

## Checks

When the repository documents no checks of its own, these are the gate. With a `devenv.nix` they belong in its `enterTest`, and the tools in its `packages` ([devenv.md](devenv.md)).

```sh
nix fmt -- --ci                  # a flake with a `formatter` output; otherwise `nixfmt --check $(git ls-files '*.nix')`
statix check
deadnix --fail
nix flake check                  # a flake: evaluates every output and builds its `checks`
```

- `nixfmt` 1.5, `statix` 0.5.8 and `deadnix` 1.3 are the versions in that nixpkgs, and none is on `PATH` by itself. A flake repository gets them from its `formatter` or `devShells`, a devenv from `packages`. Elsewhere: `nix shell nixpkgs#nixfmt nixpkgs#statix nixpkgs#deadnix -c <command>`, which takes the registry's nixpkgs, so its versions move.
- `nix fmt -- --ci` exits 1 on an unformatted file and formats it. `statix check` exits 1 on a finding. `deadnix` exits 0 on one unless it gets `--fail`.
- `statix check` reads every `.nix` file below its directory that `.gitignore` leaves, so a devenv repository keeps `.devenv*` in its `.gitignore`.
- `nix flake check` builds the current system's checks. `nix flake check --no-build --all-systems` evaluates every system's outputs.
- `nil diagnostics file.nix` reports undefined names, which `statix` and `deadnix` do not.
- To read a value: `nix eval .#<attr>` (`--json` for structure), and `--show-trace` on an error. `lib.traceVal` and `builtins.trace` print during evaluation; remove them before the push.

## Language

- **`rec { }`** is the anti-pattern: its attributes read each other when defined, so an override changes one and leaves the rest. `rec { x = 1; y = x; } // { x = 2; }` is `{ x = 2; y = 1; }`. Use `let ... in`, and `finalAttrs` for a derivation ([Packages](#packages)).
- **`with pkgs;`** is the anti-pattern: it hides which names come from where, and a typo inside it passes `nil` and fails only at evaluation. Write `pkgs.git`, or `inherit (pkgs) git curl;` in a `let`.
- **`<nixpkgs>`** (`import <nixpkgs> { }`) reads `NIX_PATH`, and a flake's pure evaluation refuses it. Take `pkgs` as an argument, or `nixpkgs.legacyPackages.${system}` in a flake.
- `inherit x;` and `inherit (set) a b;` over `x = x;` and `a = set.a;`. `statix` flags both.
- An attribute path used three times or more is one set: `a = { x = 1; y = 2; z = 3; };` over `a.x = 1; a.y = 2; a.z = 3;` (`statix`'s `repeated_keys`).
- `//` is shallow: `{ a.x = 1; } // { a.y = 2; }` drops `a.x`. Use `lib.recursiveUpdate` for plain data, and `lib.mkMerge` inside modules.
- A condition inside a value is `lib.optionals`, `lib.optional`, `lib.optionalString` or `lib.optionalAttrs`, over `if c then [ x ] else [ ]`.
- A program's path is `lib.getExe pkg` (it reads `meta.mainProgram`) or `lib.getExe' pkg "name"`, never `"${pkg}/bin/name"`.
- Every value interpolated into a shell script goes through `lib.escapeShellArg` (a list through `lib.escapeShellArgs`).
- A config file is `(pkgs.formats.json { }).generate "app.json" attrs` (`formats.toml` and `formats.yaml` likewise), over hand-written text.
- A function argument set names only what it uses (`{ lib, pkgs, ... }:`), and `deadnix` enforces it. Keep `...` in a module.
- An invariant in a plain function is `assert lib.assertMsg cond "message";`. A module uses `assertions` ([Modules](#modules)).
- Pure evaluation (a flake's default) has no `builtins.getEnv` (it returns `""`), `builtins.currentSystem` or `<...>` lookups, and `builtins.fetchurl` and `builtins.fetchTarball` need a hash. **`--impure`** is the anti-pattern: pass the value in as an argument or an input.

## Flakes

```nix
{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (
          system: f nixpkgs.legacyPackages.${system}
        );
    in
    {
      formatter = forAllSystems (pkgs: pkgs.nixfmt-tree);
      packages = forAllSystems (pkgs: {
        default = pkgs.callPackage ./package.nix { };
      });
      checks = forAllSystems (pkgs: {
        build = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      });
    };
}
```

- Outputs have fixed names, which `nix flake check` validates: `packages.<system>.<name>` (`default`), `checks`, `devShells`, `formatter`, `overlays.<name>`, `nixosModules.<name>`, `nixosConfigurations.<host>`.
- The per-system map is `lib.genAttrs` over a system list, as above, and not an extra input. `nixpkgs.legacyPackages.${system}` is nixpkgs' own evaluation, reused; `import nixpkgs { inherit system; config = ...; overlays = [ ... ]; }` only for a `config` or overlays it needs.
- **`pkgs.system`** is the anti-pattern (an evaluation warning): `pkgs.stdenv.hostPlatform.system`.
- `nixpkgs` is `nixos-unstable` for tooling, or a release branch `nixos-<yy.mm>` for a deployed system.
- Every input that takes a nixpkgs follows yours, so there is one: `inputs.<name>.inputs.nixpkgs.follows = "nixpkgs";`. Without it `flake.lock` holds a second node (`nixpkgs_2`). `nix flake metadata` prints the tree.
- A source that is not a flake is `inputs.<name> = { url = "..."; flake = false; };`; the input is its store path.
- `flake.lock` is committed. `nix flake update` moves every input, and `nix flake update <input>` one. Run it when the ticket asks, as a commit of its own. `--update-input` is deprecated.
- A flake sees git-tracked files only: a new file fails with "is not tracked by Git" until `git add` (`git add -N` marks it without staging).

## Modules

```nix
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.services.demo;
in
{
  options.services.demo = {
    enable = lib.mkEnableOption "the demo service";
    package = lib.mkPackageOption pkgs "hello" { };
    port = lib.mkOption {
      type = lib.types.port;
      default = 8080;
      description = "TCP port to listen on.";
    };
    tokenFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Absolute path of a file holding the token, read at run time.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = cfg.tokenFile == null || lib.hasPrefix "/" cfg.tokenFile;
        message = "services.demo.tokenFile must be an absolute path.";
      }
    ];
    systemd.services.demo = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig = {
        StateDirectory = "demo";
        ExecStart = "${lib.getExe cfg.package} --greeting hi";
        DynamicUser = true;
        LoadCredential = lib.optional (cfg.tokenFile != null) "token:${cfg.tokenFile}";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
      };
    };
  };
}
```

- A module's options live under one namespace, with `lib.mkEnableOption` for the switch and `lib.mkPackageOption pkgs "<name>" { }` for the package. Each option has a `type` and a `description`.
- Types: `types.port` (rejects 70000), `types.str`, `types.enum [ ... ]`, `types.listOf`, `types.attrsOf`, `types.nullOr`, `types.package`, `types.lines` (definitions concatenate), `types.submodule`. `types.string` is gone: `types.str`.
- Free-form settings are `(pkgs.formats.json { }).type`: definitions merge key by key, and `.generate` writes the file.
- A set of named things is `types.attrsOf (types.submodule ({ name, ... }: { options = { ... }; }))`; `name` is the key.
- **`if config.x then { ... } else { ... }`** as the value of `config`, and an `imports` list built from `config`, are the anti-patterns: both fail with "infinite recursion". The condition is `lib.mkIf cfg.enable { ... }`, and `if` is fine inside a value.
- Conditional sections beside unconditional ones are `config = lib.mkMerge [ { ... } (lib.mkIf cond { ... }) ];`.
- Two different definitions of a `types.str` option fail with "has conflicting definition values" (equal ones merge). A default the module sets for the user's option is `lib.mkDefault`, and `lib.mkForce` overrides every other definition. `lib.mkBefore` and `lib.mkAfter` order `types.lines` definitions.
- A condition on other options is an `assertions` entry (`{ assertion; message; }`), and `warnings` for a suspect-but-valid setting. A failed assertion fails `nix flake check` and the system build.
- A service sets `DynamicUser = true`, `NoNewPrivileges = true`, `ProtectSystem = "strict"` and `StateDirectory`, and takes a secret through `LoadCredential`.
- Test a module that declares only its own options without a host: `(lib.evalModules { modules = [ ./module.nix { _module.args.pkgs = pkgs; } { services.demo.enable = true; } ]; }).config`. A module that sets NixOS options needs a host: `nix eval .#nixosConfigurations.<host>.config.services.demo.port`. Behaviour is a `checks` output, `pkgs.testers.runNixOSTest { name = "demo"; nodes.machine = { imports = [ self.nixosModules.default ]; services.demo.enable = true; }; testScript = ''...''; }`, which boots a VM and needs `/dev/kvm`.

## Packages

```nix
{ lib, stdenv }:
stdenv.mkDerivation (finalAttrs: {
  pname = "demo";
  version = "1.0";
  src = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./src
      ./Makefile
    ];
  };
  strictDeps = true;
  makeFlags = [
    "PREFIX=${placeholder "out"}"
    "VERSION=${finalAttrs.version}"
  ];
  meta = {
    description = "The demo program";
    license = lib.licenses.mit;
    mainProgram = "demo";
  };
})
```

- A package is one file, `package.nix`, taking its dependencies by name, and `pkgs.callPackage ./package.nix { }` fills them from nixpkgs. A different dependency is `pkg.override { zlib = myZlib; }`, a changed build is `pkg.overrideAttrs`.
- `stdenv.mkDerivation (finalAttrs: { ... })` and `finalAttrs.version`, over `rec`. An `overrideAttrs { version = ...; }` then reaches every use of `version`; it warns until `src` is overridden too.
- `strictDeps = true;` with tools that run during the build in `nativeBuildInputs` and libraries in `buildInputs`. Without `strictDeps` a tool in `buildInputs` works by accident.
- `meta` has `description`, `license` and `mainProgram`.
- `src` is `lib.fileset.toSource` over the files the build reads. **`src = ./.`** is the anti-pattern: any tracked file's change rebuilds.
- A fetch states `hash = "sha256-...";` and takes `pkgs.fetchurl`, `pkgs.fetchgit` or `pkgs.fetchzip`. Write `hash = lib.fakeHash;`, build, and copy the `got:` hash from the error.
- `substituteInPlace file --replace-fail old new`, which fails when `old` is absent, over `--replace`, which is deprecated.
- A script is `pkgs.writeShellApplication { name = "x"; runtimeInputs = [ pkgs.jq ]; text = ''...''; }`: it runs `shellcheck`, fails the build on a finding and sets `errexit nounset pipefail`. `writeShellScriptBin` does none of that.
- A Rust crate is `rustPlatform.buildRustPackage { cargoLock.lockFile = ./Cargo.lock; ... }` with `fileset` naming `Cargo.toml`, `Cargo.lock` and `src`.
- `nix build .#<name> -L` prints the build log as it runs, and `nix log .#<name>` shows it after.

## Overlays

```nix
final: prev: {
  demo = final.callPackage ./package.nix { };
  hello = prev.hello.overrideAttrs { patches = [ ./hello.patch ]; };
}
```

- An overlay is `final: prev: { ... }`. `final` supplies every dependency; `prev` supplies the attribute being replaced. `hello = final.hello.overrideAttrs ...` fails with "infinite recursion".
- Export it as `overlays.default` (`nix flake check` fails one that is not a function) and apply it with `import nixpkgs { inherit system; overlays = [ self.overlays.default ]; }`, or `nixpkgs.overlays = [ self.overlays.default ];` in a NixOS configuration.
- An overlay is for a package every consumer must see: a new one, or a fix. For one consumer, **an overlay that replaces a nixpkgs package** is the anti-pattern: it rebuilds everything that depends on it (`zlib` that way meant 241 derivations to build for `curl`), where `curl.override { zlib = ...; }` meant 2.

## Formatting and linting

- Format is `nixfmt` (the standard format of RFC 166; width 100, indent 2), run as `nixfmt file.nix ...`, or `nix fmt` in a flake. `nixfmt-rfc-style` is a deprecated alias.
- A flake's `formatter.<system>` is `pkgs.nixfmt-tree`, which formats the whole tree. `pkgs.nixfmt` as the `formatter` gets `.` from `nix fmt`, and `nixfmt` warns that passing directories is deprecated.
- A repository on another formatter keeps it. A reformatting is a commit of its own, apart from any change of meaning.
- `statix fix` applies the fixes it has for what `statix check` reports, and `deadnix --edit` deletes unused bindings and argument names. Read the diff of either.
- A lint silenced for the repository goes in `statix.toml` by name (`disabled = [ "repeated_keys" ];`), with the reason in a comment.

## Security

- Nix code never holds a secret's value: an option takes the path of a file as a string (`types.str`), and the service reads it at run time (`LoadCredential`). **`types.path`** with a `./secret` literal copies the file into the store when it is interpolated. [The `ferro` skill](../ferro/SKILL.md) says why the store is the wrong place.
- A fetch of any kind carries a hash.
- A third-party flake runs its code with your permissions, as an input and in `nix run` or `nix shell`. Add an input after reading what it does, and name a revision in the reference: `nix run github:owner/repo/<rev>#tool`.
- Unfree packages are allowed by name: `config.allowUnfreePredicate = pkg: builtins.elem (lib.getName pkg) [ "vscode" ];`. `config.allowUnfree = true` allows them all.

## Done

Before the push, each item holds:

- [ ] The repository's checks, or this page's [Checks](#checks), are green.
- [ ] The diff has no `lib.fakeHash`, `lib.traceVal`, `builtins.trace`, `--impure`, `with pkgs;`, `rec {` or `<nixpkgs>`.
- [ ] `flake.lock` is committed with any change to inputs, holds no unrelated pin moves, and each new input follows your `nixpkgs`.
- [ ] Each new file is `git add`ed, so the flake sees it.
- [ ] Each new option has its `type` and `description`, and each new fetch its `hash`.
- [ ] No secret's value is in an expression or an option default.
