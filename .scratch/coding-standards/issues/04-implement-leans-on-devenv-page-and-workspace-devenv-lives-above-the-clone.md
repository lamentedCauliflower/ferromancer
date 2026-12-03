# 04: `implement` leans on the devenv page; a Workspace-only devenv lives above the clone

**What to build:** Step 3 of the `implement` skill holds two kinds of devenv knowledge:
- the Workspace routine, which belongs to `implement`;
- how devenv works, which now has its own page in `coding-standards`. The rule that a `languages.<lang>.version` pin needs that language's extra input (`rust-overlay`, `nixpkgs-python`) is the clearest case. It is said in both places for Rust and only in `implement` for Python.

Step 3 keeps the routine and points at the devenv page for how to write a `devenv.nix`. The version-pin rule then lives only on the page, which gains the Python input beside Rust's.

The routine itself can shrink. Today an Implementer whose repository has no `devenv.nix`, but who needs a toolchain that is not on `PATH`, does all of this:
- runs `devenv init` in the clone;
- undoes its `.gitignore` edit;
- lists five patterns in `.git/info/exclude`;
- checks `git status` before each commit.

devenv 2.2+ looks for `devenv.nix` in every parent directory, and runs `devenv shell -- <command>` in the directory it was called from. A `devenv.nix` written one directory above the clone serves every command inside it, and the clone is never touched. Prove it in a Run, then make it the routine.

**Blocked by:** 02 (Every Agent has the `coding-standards` skill), so every Implementer has the page step 3 points to.

**Status:** ready-for-agent

- [ ] Step 3 of `implement` covers only the Workspace routine:
  - use the repository's devenv when it has one;
  - otherwise use its own tooling;
  - write a devenv of your own only when a toolchain is missing, and keep it out of the pull request.

  For how to write a `devenv.nix`, it points at the devenv page of `coding-standards`.
- [ ] The version-pin rule is stated once, on the devenv page, for Rust (`rust-overlay`) and Python (`nixpkgs-python`). `implement` no longer states it.
- [ ] A devenv of the Run's own is written in the directory above the clone. `devenv shell -- <command>` and `devenv test`, run inside the clone, use it, and the clone's `.gitignore`, `.git/info/exclude` and `git status` stay untouched. The `devenv init` and exclude steps are gone from the skill.
- [ ] The `nix-devenv` boot check shows it in a Run:
  - the repository has no `devenv.nix`;
  - a `devenv.nix` above the clone enables a toolchain the Workspace lacks;
  - a command inside the clone uses that toolchain;
  - `git status` in the clone is clean.
- [ ] If the parent-directory devenv does not work in a Run, keep today's routine and record what failed in the Notes, with the evidence. The pointer and the single version-pin rule land either way.
- [ ] The flake check's assertions on the `implement` skill (the `devenv shell --`, `devenv test` and `.git/info/exclude` greps) match what the skill now says.
- [ ] `skills-gt`, `pi-bundle` and the `nix-devenv` VM check pass.
