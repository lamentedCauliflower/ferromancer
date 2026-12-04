# devenv

devenv 2.4: which feature fits each need in a repository's `devenv.nix` and `devenv.yaml`, and how to drive what they declare.

## Look before editing

- `devenv info` lists the environment's variables, packages, scripts and processes.
- `devenv eval <option>` prints an option's evaluated value as JSON (`devenv eval env.DATABASE_URL`), so you can check what a change resolved to.
- `devenv tasks list` shows the task graph, and `devenv search <name>` finds packages and options.
- A command with pipes or `&&` runs as one shell: `devenv shell -- bash -c 'cargo build && ./target/debug/app --help'`.

## Toolchains and tools

- A language is `languages.<lang>.enable = true;`. It brings the compiler, formatter, language server and linker settings together, so it wins over listing `pkgs.cargo` and `pkgs.rustc` in `packages`.
- `languages.<lang>.version` pins a version only once the language's extra input is in `devenv.yaml`: `rust-overlay` for Rust, `nixpkgs-python` for Python. devenv's error prints the `devenv inputs add` line to run; add `--follows nixpkgs` to it (see Inputs and the lock). Without the input leave `version` unset, which takes nixpkgs' default.
- `packages` holds every other tool, by its nixpkgs name (`devenv search` finds it).
- A tool the project needs goes in `packages`, so every Run and developer gets it from the lock. `cargo install`, `npm install -g` and `pip install --user` leave it on one machine. For Rust these are `pkgs.cargo-nextest`, `pkgs.cargo-insta`, `pkgs.cargo-deny`, `pkgs.sqlx-cli`, `pkgs.cargo-shear` and `pkgs.bacon`.
- A language's own installer runs from its module, over a hand-written `enterShell` line: `languages.javascript.npm.install.enable` (or `pnpm`, `yarn`, `bun`), and `languages.python.uv.enable` with `uv.sync.enable`, which needs a `pyproject.toml` first: with none the shell fails with "No pyproject.toml found" (`uv init` writes one).
- An unfree package is allowed by name in `devenv.yaml` (`nixpkgs.permitted_unfree_packages: [ ... ]`), over `nixpkgs.allow_unfree: true` for everything.

## Rust

- `languages.rust.enable = true;` alone takes nixpkgs' toolchain at the locked revision: rustc, cargo, clippy, rustfmt and rust-analyzer, with no extra input.
- A repository with a `rust-toolchain.toml` sets `languages.rust.toolchainFile = ./rust-toolchain.toml;`, so rustup users and devenv build with one toolchain.
- These need the `rust-overlay` input, added as above:
  - `toolchainFile`;
  - `channel` (`"stable"`, `"beta"`, `"nightly"`);
  - `targets` (`"wasm32-unknown-unknown"`, cross targets);
  - components beyond the defaults (`"miri"`).
- `languages.rust.rustflags` and the `mold`, `wild` and `cranelift` options set `RUSTFLAGS` or Cargo's environment.
  - That overrides `[build] rustflags` in `.cargo/config.toml`.
  - Every crate compiles again under the new flags, missing the shared cache.
  - Turn them on only for a need the ticket names.

## Services and processes

- A database, cache or broker is `services.<name>.enable = true;` (postgres, redis, mysql and the rest), with its data under `.devenv/state`. A hand-written process that starts the same server is a reimplementation of that service.
- Each service exports how to reach it; build the application's settings from those values, never from copied literals.
  - postgres listens on a Unix socket by default and exports `PGHOST` and `PGPORT`.
  - `services.postgres.listen_addresses = "127.0.0.1";` when a tool needs TCP.

  ```nix
  services.postgres = { enable = true; initialDatabases = [ { name = "app"; } ]; };
  env.DATABASE_URL = "postgres:///app?host=${config.env.PGHOST}&port=${toString config.env.PGPORT}";
  ```

- A process others depend on has a `ready` probe (`ready.exec` or `ready.http.get`), and they wait for it with `after`, never with `sleep`.
- Ports come from `ports.<name>.allocate`, which takes the first free port from its base. Read the port back through `config.processes.<process>.ports.<name>.value`:

  ```nix
  { config, ... }:
  let port = config.processes.api.ports.http.value; in
  {
    services.postgres.enable = true;
    processes.api = {
      ports.http.allocate = 8080;
      exec = "my-api --port ${toString port}";
      after = [ "devenv:processes:postgres" ];
      ready.http.get = { inherit port; path = "/health"; };
    };
  }
  ```

- To run them in a Run:
  - `devenv up -d` starts them detached;
  - `devenv processes wait` blocks until every probe passes;
  - `devenv processes logs <name>` shows why one failed;
  - `devenv down` stops them when done.

  `devenv test` starts and stops them itself.

## Setup

- Setup work is a task with a `status` command or `execIfModified`, so it runs only when there is work to do. `enterShell` runs on every shell, and in every `devenv shell --` command.

  ```nix
  tasks."app:install" = {
    exec = "npm ci";
    execIfModified = [ "package-lock.json" ];
    before = [ "devenv:enterShell" ];
  };
  ```

- Setup a process needs (a migration, a seed) runs `after` that process and names it in `wantedBy`. Without `wantedBy`, `devenv up` skips it.

  ```nix
  tasks."app:migrate" = {
    exec = "sqlx migrate run";
    after = [ "devenv:processes:postgres" ];
    wantedBy = [ "devenv:processes:postgres" ];
  };
  ```

- Task names are `<namespace>:<name>`. `devenv tasks run <namespace>` runs a whole namespace.

## One check command

- `devenv test` is the repository's whole check, the one command an Agent, a reviewer and CI each run.
- Every check goes in `enterTest` (or in a task with `before = [ "devenv:enterTest" ]`), so none lives only in CI configuration or a README. The checks themselves are the language page's (rust.md's Checks), one per line: `enterTest` runs under `set -euo pipefail`, so the first failing check fails the run.
- `config.devenv.isTesting` leaves dev-only processes out of the test run:

  ```nix
  processes = { api.exec = "cargo run"; }
    // lib.optionalAttrs (!config.devenv.isTesting) { watcher.exec = "bacon"; };
  ```

- A formatter or linter that should also gate each commit is `git-hooks.hooks.<name>.enable = true;` (`rustfmt`, `clippy`, `nixfmt` and others), and `devenv test` runs it too. It needs the `git-hooks` input, and devenv's error prints the line to add it. `.pre-commit-config.yaml` is generated, so it stays out of git.

## Scripts and environment

- A command the project repeats is `scripts.<name>.exec` with a `description`, and its own `packages` when only it needs them. A script is on `PATH` inside the environment, so `devenv shell -- <name>` runs it.
- `env.<NAME>` holds settings, never secrets: everything in `devenv.nix` ends up in a world-readable Nix store.
- A secret is declared in `secretspec.toml` and loaded at run time by the one process that needs it: `secretspec run -- <command>`.

## Inputs and the lock

- `devenv.lock` is committed beside `devenv.yaml`.
- An input is added with `devenv inputs add <name> <url> --follows nixpkgs`, so every input shares the one nixpkgs.
- `devenv update` moves every pin. Run it when the ticket asks, as a commit of its own. `devenv update <input>` moves one.
- A `devenv.nix` that uses a feature newer than 2.0 (a task's `wantedBy` needs 2.3.2) states it in `devenv.yaml`: `require_version: ">=2.4"`.
- Personal overrides go in `devenv.local.nix` and `devenv.local.yaml`, which `devenv init`'s `.gitignore` keeps out of git, with `.devenv*`.

## Variants and scale

- Variants of one environment are `profiles.<name>.module`, chosen with `devenv --profile <name>`, over copies of `devenv.nix`.
- A monorepo lists each part's directory under `imports` in `devenv.yaml`. At the root their environments merge, and each directory still works on its own.
- `config.git.root` anchors a task's `cwd` in a monorepo: `cwd = "${config.git.root}/backend";`.
- A Nix package of a Rust crate is `outputs.<name> = config.languages.rust.import ./. { };`, built with `devenv build`, which prints the store paths as JSON.

## Done

Before the push of a change to `devenv.nix` or `devenv.yaml`, each item holds:

- [ ] `devenv test` is green, and `devenv up -d` then `devenv processes wait` succeeds when the change touches processes.
- [ ] `devenv.lock` is committed with any change to inputs, and holds no unrelated pin moves.
- [ ] No secret in `env`, and no port or socket path written as a literal.
- [ ] Each new tool is in `packages` or a language module, never installed by hand.
