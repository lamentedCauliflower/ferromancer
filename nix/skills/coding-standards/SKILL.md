---
name: coding-standards
description: "Coding standards, a page per language of preferred patterns and anti-patterns. Use before writing, reworking or reviewing Rust, Python, TypeScript or JavaScript, Nix (flakes, modules, packages, overlays), or a devenv (devenv.nix, devenv.yaml, its processes)."
---

# Coding standards

The repository decides first: whatever its docs, its lint and format configuration, or its code throughout already settle, follow it. These pages decide what it leaves open.

Read the page of each language your change touches, before writing:

- Rust (`*.rs`, `Cargo.toml`): [rust.md](rust.md)
- Python (`*.py`, `pyproject.toml`): [python.md](python.md)
- TypeScript and JavaScript (`*.ts`, `*.tsx`, `*.js`, `package.json`, `tsconfig.json`): [typescript.md](typescript.md)
- Nix (`*.nix`, `flake.nix`, `flake.lock`): [nix.md](nix.md), the language and its flakes, modules, packages and overlays
- devenv (`devenv.nix`, `devenv.yaml`, starting a repository's processes): [devenv.md](devenv.md), the options and features a repository's devenv uses

A `devenv.nix` takes both pages: devenv.md decides what it declares, nix.md how its expressions are written.

Each rule leads with the target; a name in bold is a pattern or anti-pattern to recognise, in your own diff as in one you review.

Done when each page's Done list holds for the change, and every other rule that bears on it holds or the pull request (or your review) names the rule and says why it does not.
