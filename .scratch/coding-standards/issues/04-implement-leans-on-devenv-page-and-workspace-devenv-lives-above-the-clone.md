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

**Status:** done

- [x] Step 3 of `implement` covers only the Workspace routine:
  - use the repository's devenv when it has one;
  - otherwise use its own tooling;
  - write a devenv of your own only when a toolchain is missing, and keep it out of the pull request.

  For how to write a `devenv.nix`, it points at the devenv page of `coding-standards`.
- [x] The version-pin rule is stated once, on the devenv page, for Rust (`rust-overlay`) and Python (`nixpkgs-python`). `implement` no longer states it.
- [x] A devenv of the Run's own is written in the directory above the clone. `devenv shell -- <command>` and `devenv test`, run inside the clone, use it, and the clone's `.gitignore`, `.git/info/exclude` and `git status` stay untouched. The `devenv init` and exclude steps are gone from the skill.
- [x] The `nix-devenv` boot check shows it in a Run:
  - the repository has no `devenv.nix`;
  - a `devenv.nix` above the clone enables a toolchain the Workspace lacks;
  - a command inside the clone uses that toolchain;
  - `git status` in the clone is clean.
- [x] If the parent-directory devenv does not work in a Run, keep today's routine and record what failed in the Notes, with the evidence. The pointer and the single version-pin rule land either way.
- [x] The flake check's assertions on the `implement` skill (the `devenv shell --`, `devenv test` and `.git/info/exclude` greps) match what the skill now says.
- [x] `skills-gt`, `pi-bundle` and the `nix-devenv` VM check pass.

## Notes

All boxes ticked. A `devenv.nix` one directory above the clone works.

- **Step 3** (box 1): `nix/skills/implement/SKILL.md` step 3 keeps the Workspace routine: the repository's devenv if it has one, else its own tooling, else (a toolchain missing) a `devenv.nix` in the directory above the clone, which keeps it out of the pull request. It points at the devenv page of `coding-standards` for how to write it, and keeps "devenv in the repository is a decision for the ticket".
- **Version pin** (box 2): the rule is one bullet under "Toolchains and tools" in `nix/skills/coding-standards/devenv.md`: `rust-overlay` for Rust, `nixpkgs-python` for Python, the input is added from devenv's error (with `--follows nixpkgs`, per "Inputs and the lock"), else leave `version` unset. `implement` no longer says it; `rust.md` never did (no `overlay` in it). The devenv page's Rust section said it too (`version` in its list of what needs `rust-overlay`, and "devenv's error prints the `devenv inputs add` line"): both went into the new bullet. The bullet does not spell the `devenv inputs add` URLs: the check `pi-bundle` greps the reviewer's skills for `github`, and the error prints the line (I ran a `languages.python.version` without the input: it prints `devenv inputs add nixpkgs-python github:cachix/nixpkgs-python`, without `--follows`, hence the pointer to the Inputs section).
- **Outside the VM** (box 3), devenv 2.4.0: a scratch `par/devenv.nix` (`packages = [ pkgs.hello ]`, no `devenv.yaml`) above `par/clone` (a git repository holding `README`). `cd clone && devenv shell -- hello` printed `Hello, world!`; `devenv test` ran (its `enterTest` was `hello > test-ran`, so the only thing `git status` showed was that `test-ran`, written by the test itself). devenv wrote `.devenv`, `devenv.lock` into `par/`, nothing into `clone/` but `test-ran`: `.git/info/exclude` held only its stock comments, no `.gitignore`. The skill's `devenv init` and exclude steps are gone.
- **`nix-devenv` check** (box 4): a new `above` mode in `nix/boot-test/nix-pi.sh`, asserted in `nix/boot-test/nix-devenv.py`. The Run moves the sample's `devenv.yaml` (the offline inputs) up a directory, writes a `devenv.nix` there (`hello`, `enterTest = "hello | grep -q Hello"`), makes a clone with only a `README`, and runs `devenv shell -- hello` and `devenv test` in it. Result from the passing run: `bare=none` (the Workspace lacks `hello`), `shell=Hello, world!`, `test=0`, `above=.devenv devenv.lock` (devenv's files are above), `exclude=same` (hash of `.git/info/exclude` unchanged), `files=README`, `status=[]`. A first run of the check failed on my own script (`git commit` has no identity in the fake Pi's Workspace: `status=[A  README]`); fixed by committing with `-c user.name`. Its `devenv test` could not have passed without the parent devenv, as `hello` is not on the Workspace's `PATH` and a missing `devenv.nix` is an error.
- **Fallback** (box 5): not needed, the parent-directory devenv worked.
- **Flake assertions** (box 6): in `pi-bundle` the `.git/info/exclude` grep became `grep -qF 'directory above the clone'`, and three `... && exit 1` greps (the form ticket 01 made work; a bare `!` would not fail the check) require that `implement` no longer says `devenv init`, `rust-overlay` or `nixpkgs-python`. The `devenv shell --` and `devenv test` greps still match.
- **Checks** (box 7), each built and exited 0: `skills-gt`, `pi-bundle`, and `nix-devenv` (the VM check, about 25 min wall for each of two runs; the first run failed as above).
- **Not done / for the reviewer**: in a Chat Run "the directory above the clone" is wherever the Operator's clone landed, not necessarily a Workspace's home, and a `devenv.nix` in a directory further up would be found by the same rule; I did not test that case. `devenv test` above a clone also leaves its own outputs (for example a file the test writes) in the clone, which is the test's, not devenv's. Negative run of the new greps: with `devenv init` appended to `implement`, `pi-bundle` failed (rc 1); reverted, and the final `pi-bundle` run above is on the committed text.
