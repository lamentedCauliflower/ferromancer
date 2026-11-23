# 124: Port the review and rework-cap checks to the harness

**What to build:** Move `nix/boot-test/review.py` and `nix/boot-test/rework-cap.py` onto the ticket 122 harness, as ticket 123 did for `sweep`, then delete both VM checks. They test:

- the review trigger
- reviewers in series
- Rework, also through two reviewers by the code-review and implement skills' own commands (ticket 50)
- a reviewer's refused push (ticket 92)
- the Rework cap for an implementer's and an owner's pull request

In the VM these are the longest chains of Runs. In the full suite `review` took about 312 s of test script and `rework-cap` 318 s, over 180 s of which was waiting for Run after Run. Found benchmarking the test loop (tickets 110–125).

**Blocked by:** 123 (Port the sweep check to the harness)

**Status:** done

- [x] Every scenario of `review.py` and `rework-cap.py` is a Rust test on the harness, and each assertion keeps its meaning. Sleeps for sweeps become calls of the pass, and Runs that must be live are held.
- [x] The fake Pi's review and Rework steps come from the same shared file as the VM checks' (ticket 122), and the skills' command blocks are read from `nix/skills/*/SKILL.md`, as the VM checks read them. Whatever those commands run (`gt`, the Gitea CLI from `nix/gitea-cli.nix`, `git`, `curl`) is on the tests' path, in devenv and in the `cargo-test` check.
- [x] The pull request branch named to hurt (`review.py`, line 16: a leading `-`, `%` and `$`) stays tested end to end. The seed part runs with the harness. The systemd part (`%` and `$` in `systemd-run`'s command line) only exists in the VM: keep that assertion in a VM check that already starts Runs (e.g. `runs` or `boot`), and say where in the notes.
- [x] The `review` and `rework-cap` checks are gone: their `mk` lines and scripts. Fix comments that point at them.
- [x] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass. Report the new tests' total time.
- [x] `nix flake check` passes

## Notes

- `review.py`'s sections start at lines 12, 42, 63 and 86. `rework-cap.py` is one loop over two repos (`cap` for `dev`, `capo` for `boss`).

## What the port took

- Six Rust tests on the ticket 122 harness (`src/testgitea.rs`), one per VM section: `the_review_trigger_starts_a_review_at_the_pull_requests_head_and_merges_it`
  (r5), `reviewers_run_in_series_in_request_order` (r6), `the_authors_rework_asks_the_reviewer_again_and_the_next_review_merges` (rw),
  `two_reviewers_meet_again_through_a_rework_by_the_skills_own_commands` (rw2), and `the_rework_cap_for_an_implementers_pull_request` / `..._an_owners_...`
  (`cap`/`dev`, `capo`/`boss`) over one shared `the_rework_cap(name, who)`.
- Every "N sweeps go by" sleep became N calls of `Ferro::pass`. Nothing is held: none of these chains needs a Run live while passes go by, they need the
  Runs of one item to come one after another, so `passes_until` calls the pass every 200 ms until the expected count of ended Runs is there (the VM's
  every-2-s sweep, only faster). What does not become a pass call is `runnable::REQUESTS_SETTLE`: a review may not start until its requests have been
  quiet for 5 s (ticket 96), so the passes wait it out by themselves — no test sleeps on the clock beyond that rule, and the two cap tests spend most of
  their time there (4 rounds × 5 s).
- The pull request branch is pushed by `git` as its author (`branch_with_pr_txt`), as the VM's `git push 'HEAD:refs/heads/<name>'` did, not by Gitea's
  contents API: that refuses a branch name beginning with `-` ("broken git command argument"). So the r5 test creates the very branch named to hurt,
  `--upload-pack=touch${IFS}pwned-%h-%H-${HOME}-$$`, end to end: the reviewer's step reads `branch=HEAD`, `head=<the branch's commit>`,
  `file=from-the-pr`, `pwned=no`, `merge=200`, and the test also asserts no `pwned*` file is left in the Run's clone (the file the option would have made).
  The systemd part is in the VM: `nix/boot-test/runs.py:148-151`, the `ferro-run` helper's own argument — `%h`, `${HOME}`, `$$` and the `-`-leading name
  above must reach `systemd-run` unchanged (`test "$1" = "$2"` inside the unit). It was that line already (`%h ${HOME} $$ $1`); the ticket's name
  replaces it, so the assertion now carries all three hazards of the branch and the check stays the one already starting Runs.
- Fixing the branch name turned up that the harness's `opened()` helper cannot use the contents API for it, so all four review scenarios push with git as
  the author — the same path a Run takes, and the one the `pwned`/`head` assertions are about.
- `gt` (the Gitea CLI from `nix/gitea-cli.nix`) joined devenv's `packages` and the `cargo-test` check's `nativeCheckInputs` (ticket 124; `git` and `curl`
  were already there): rw2 and the reworks run the code-review and implement skills' own command blocks, read out of `nix/skills/*/SKILL.md` by the shared
  `nix/boot-test/task-run.sh`, exactly as the VM checks do. No change to that file was needed.
- `unhealthy_ghoul()` was setup for the VM's per-sweep provisioning, never an assertion: `Ferro::pass` provisions every pass, and the first pass has
  already provisioned every Agent, so nothing replaces it.
- The two checks are gone: `nix/boot-test.nix`'s `review` and `rework-cap` `mk` lines, `nix/boot-test/review.py` and `nix/boot-test/rework-cap.py`.
  Nothing outside them pointed at them (the task-run.sh comments name the repos, not the checks).
- Times, each alone: r5 **9.2 s**, r6 **8.6 s**, rw **14.4 s**, rw2 **22.8 s**, the two caps **25.8 s** together (~13 s each) — about **80 s** together,
  against `review`'s ~312 s and `rework-cap`'s ~318 s of VM test script.
- Warm `devenv shell -- cargo test`: **38.1 / 39.1 s** (65 tests in the bin suite, 37-39 s of it; the six new tests take 15-30 s each under the suite's
  parallel load, all overlapped). Before: **15.6 / 16.4 s** (ticket 123). Three more full runs and five more runs of the new tests were green;
  `a_blocked_issue_starts_nothing_then_one_run_that_holds_its_claim` now shares the `tool_out`/`session_file` helpers the new tests use.
- `nix build .#checks.x86_64-linux.cargo-test`: checkPhase **57 s**, 65 + 6 + 2 tests green, a no-op on the second invocation. `gt` and the skills' blocks
  work in the sandbox.
- `nix build .#checks.x86_64-linux.runs` (the check with the branch-named-to-hurt systemd assertion): **250.7 s** of test script, green.
- `nix flake check -L --keep-going`, once: 8 m 11 s, every check green except `chat`, which failed reading a live Run's session file
  (`json.decoder.JSONDecodeError` at 16.6 kB, `prelude.py`'s `ask` → `cat ...jsonl | splitlines()` mid-write): the pre-existing flake ticket 122 recorded
  ("chat failed decoding a 20 kB JSON body cut short") and ticket 113's subject. `.#checks.x86_64-linux.chat` alone right after: green, 83.6 s. No
  `review` or `rework-cap` check in the run any more. The criterion is left unticked for the reviewer's full-suite run.
