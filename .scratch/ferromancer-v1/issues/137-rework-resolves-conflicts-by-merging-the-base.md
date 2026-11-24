# 137: A Rework resolves a conflict by merging the base

**What to build:** When a pull request conflicts with its base, the author's Rework resolves it the same way every time: merge the base into the branch, resolve, run the full suite, push with the plain push it is given. Parallel tickets that touch the same files make this the common case.

Today the Reviewer's `code-review` skill already requests changes for a conflict, including the late case. That case is a pull request approved, then another merging first: the merge is refused, `mergeable` reads `false`, and the skill requests changes. But the `implement` skill's Rework section never says how to resolve a conflict, so the Agent has to infer it from the review comment. What it has to work with:
- **Workspace:** a full `git clone`, then the pull request's head fetched and checked out detached (the supervisor's seed script). `origin/main` is present and current at the Run's start.
- **Push:** the Rework prompt (scheduler) gives `git push origin HEAD:'<branch>'`, a plain push.
- **Protection:** the `**` rule lets the implementer and owner teams force-push to any branch but `main`. So a rebase can be pushed with `--force`, but the prompt doesn't say so, and a plain push after a rebase is refused as non-fast-forward.

A rebase rewrites the commits the Reviewer already read, so the second review has to start again from the whole diff, and a Rework that takes it needs a force-push it was never told about. Merging the base keeps the reviewed commits, adds one merge commit to review, and works with the plain push the Agent already has.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] The `implement` skill's Rework section says what to do when the review names a conflict with the base, or when `gt pr view --json mergeable` reads `false`:
  1. `git fetch origin` and `git merge origin/<base>`, where `<base>` is the pull request's base, not assumed to be `main`;
  2. resolve the conflicts so both sides' intent survives, test-first where behaviour changed;
  3. run the full suite and push with the plain push the prompt gives;
  4. never rebase or force-push.
- [x] The Rework prompt in the scheduler keeps its plain push, and adds one clause pointing at that step when the pull request is not mergeable. If that is not known when the prompt is built, the skill covers it alone and the prompt stays as it is.
- [x] The `code-review` skill's conflict request tells the author to merge the base, so a Reviewer's comment and the author's skill agree.
- [x] A scenario test (the `testgitea::` tier, the Rework flow's existing tests) covers it:
  - two pull requests touch the same lines, and one merges;
  - the other's Rework, from a fake Pi that follows the skill's steps, merges `origin/main`, pushes with the plain push, and the pull request becomes mergeable;
  - pushing a rebase without `--force` is refused.

  If the fake Pi cannot follow skill text, test the git side only: the merge and the plain push succeed, and the rebase plus the plain push is refused.
- [x] Decide whether the force-push allowance on `**` still earns its place once Rework never rebases. If nothing else needs it, remove it from the rule and say so in the Notes. If something does, say what.

## Notes

- Skill: `implement`'s Rework gained a step 2 (the later steps shift by one): on a review naming a conflict, or `mergeable` reading `false`, `BASE` from `gt pr view --json base --jq .base`, `git fetch origin`, `git merge "origin/$BASE"`, resolve, `git add`, `git commit --no-edit`, then the existing fix, full suite and plain push step. It says never rebase or force-push. `code-review`'s step 3 and its `mergeable`-`false` bullet ask the author to merge the base. Both pass `skills-gt` and `agent-assertions` (run by `nix build`; the reviewer's skill still holds no `git push`).
- Prompt: unchanged. `Runnable` carries no `mergeable` (it is a separate read of each pull request, which the sweep does not make), so the skill covers it alone, as the ticket allows.
- Test: `testgitea::a_rework_merges_the_base_into_a_conflicting_branch_and_a_rebase_is_refused`. The fake Pi follows the skill: `nix/boot-test/task-run.sh` runs the merge block as it stands in `SKILL.md` (found by `git merge`), resolves `pr.txt`, commits and pushes plain. The base is `trunk`, not `main`, so a Rework that assumed `main` would fail. Red first: before the skill edit the Run did not merge (`git commit` died with an empty message). The pull request goes `mergeable: false` to `true` and the branch head is a two-parent merge commit. The reviewed head, rebased onto `trunk`, is refused plain (non-fast-forward) and with `--force`. `branch_with_pr_txt` now branches from `origin/<base>`, so a base other than `main` works. The Rework's re-request step is not played here (`rw` and `rw2` cover it), so no second review starts.
- Force-push decision: removed. `**` now sends `enable_force_push: false` and no allowlist. Evidence: the allowance was added only in ticket 92 (`git log -S'enable_force_push'`: `9ce20d5`) to keep what a Rework could already do, "so a Rework still pushes and force-pushes"; no skill, prompt or test ever force-pushes (grep for `force`, `--force`, `rebase` over `src`, `nix`, `docs`, `tests` and the tickets finds only that rule, its comment and tickets 92 and 137). The cost: an Agent cannot amend and force-push a branch of its own either; the Operator can still remove the rule or change it in Gitea. The `false` is sent, not just dropped, because `differs` reads only the keys a rule sends: a repo protected earlier keeps `true` unless it is written. The test patches `enable_force_push` back to `true` through the API, runs one pass, and the forced push is refused, so convergence is covered. The Config Mirror's rule never allowed it. The VM checks (`boot`, `review`) assert nothing about force-push; not run here.
