# 124: Port the review and rework-cap checks to the harness

**What to build:** Move `nix/boot-test/review.py` and `nix/boot-test/rework-cap.py` onto the ticket 122 harness, as ticket 123 did for `sweep`, then delete both VM checks. They test:

- the review trigger
- reviewers in series
- Rework, also through two reviewers by the code-review and implement skills' own commands (ticket 50)
- a reviewer's refused push (ticket 92)
- the Rework cap for an implementer's and an owner's pull request

In the VM these are the longest chains of Runs. In the full suite `review` took about 312 s of test script and `rework-cap` 318 s, over 180 s of which was waiting for Run after Run. Found benchmarking the test loop (tickets 110–125).

**Blocked by:** 123 (Port the sweep check to the harness)

**Status:** ready-for-agent

- [ ] Every scenario of `review.py` and `rework-cap.py` is a Rust test on the harness, and each assertion keeps its meaning. Sleeps for sweeps become calls of the pass, and Runs that must be live are held.
- [ ] The fake Pi's review and Rework steps come from the same shared file as the VM checks' (ticket 122), and the skills' command blocks are read from `nix/skills/*/SKILL.md`, as the VM checks read them. Whatever those commands run (`gt`, the Gitea CLI from `nix/gitea-cli.nix`, `git`, `curl`) is on the tests' path, in devenv and in the `cargo-test` check.
- [ ] The pull request branch named to hurt (`review.py`, line 16: a leading `-`, `%` and `$`) stays tested end to end. The seed part runs with the harness. The systemd part (`%` and `$` in `systemd-run`'s command line) only exists in the VM: keep that assertion in a VM check that already starts Runs (e.g. `runs` or `boot`), and say where in the notes.
- [ ] The `review` and `rework-cap` checks are gone: their `mk` lines and scripts. Fix comments that point at them.
- [ ] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass. Report the new tests' total time.
- [ ] `nix flake check` passes

## Notes

- `review.py`'s sections start at lines 12, 42, 63 and 86. `rework-cap.py` is one loop over two repos (`cap` for `dev`, `capo` for `boss`).
