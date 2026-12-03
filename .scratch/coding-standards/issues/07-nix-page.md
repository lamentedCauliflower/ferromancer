# 07: Nix page

**What to build:** A page in the `coding-standards` skill for writing Nix itself, at the depth of the Rust page. It covers the Nix language, flakes and their inputs, NixOS modules (options, types, `mkIf` and `mkMerge`), packages and `callPackage`, overlays, formatting, and the linters for dead and unidiomatic code. It ends on a Done checklist. The devenv page keeps devenv's own features. This page is the Nix code underneath, wherever it appears: a flake, a module, a package, or a `devenv.nix`'s expressions.

Each rule leads with its target, and each anti-pattern is named with its replacement. Research the Nix version and tools an Agent actually gets (the guest's Nix, and nixpkgs at the pinned revision), and primary sources only (the Nix manual, the nixpkgs manual, the RFCs for formatting). Check every claim in a scratch project before it goes on the page. Written with the writing-for-agents discipline.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The page covers language idioms, flakes and inputs, modules, packages, overlays, formatting and linting, security and a Done checklist. Rules name exact functions, tools and commands, not general advice.
- [ ] Every expression, command and version claim was evaluated or run in a scratch project with the Ferro's own Nix. The Notes record the versions and what was run.
- [ ] Nothing restates the devenv page or the `ferro` skill. The shared Nix store and its secrets belong to `ferro`; the page points to it.
- [ ] The skill's router lists the page with its triggers (`*.nix`, `flake.nix`, `flake.lock`), and the skill's description gains one trigger for Nix, kept distinct from the devenv trigger.
- [ ] The Notes list the sources read, with links.
- [ ] `skills-gt` and `pi-bundle` pass.
