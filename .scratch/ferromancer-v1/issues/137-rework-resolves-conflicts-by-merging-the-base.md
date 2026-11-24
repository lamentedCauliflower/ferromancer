# 137: A Rework resolves a conflict by merging the base

**What to build:** When a pull request conflicts with its base, the author's Rework resolves it the same way every time: merge the base into the branch, resolve, run the full suite, push with the plain push it is given. Parallel tickets that touch the same files make this the common case.

Today the Reviewer's `code-review` skill already requests changes for a conflict, including the late case. That case is a pull request approved, then another merging first: the merge is refused, `mergeable` reads `false`, and the skill requests changes. But the `implement` skill's Rework section never says how to resolve a conflict, so the Agent has to infer it from the review comment. What it has to work with:
- **Workspace:** a full `git clone`, then the pull request's head fetched and checked out detached (the supervisor's seed script). `origin/main` is present and current at the Run's start.
- **Push:** the Rework prompt (scheduler) gives `git push origin HEAD:'<branch>'`, a plain push.
- **Protection:** the `**` rule lets the implementer and owner teams force-push to any branch but `main`. So a rebase can be pushed with `--force`, but the prompt doesn't say so, and a plain push after a rebase is refused as non-fast-forward.

A rebase rewrites the commits the Reviewer already read, so the second review has to start again from the whole diff, and a Rework that takes it needs a force-push it was never told about. Merging the base keeps the reviewed commits, adds one merge commit to review, and works with the plain push the Agent already has.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The `implement` skill's Rework section says what to do when the review names a conflict with the base, or when `gt pr view --json mergeable` reads `false`:
  1. `git fetch origin` and `git merge origin/<base>`, where `<base>` is the pull request's base, not assumed to be `main`;
  2. resolve the conflicts so both sides' intent survives, test-first where behaviour changed;
  3. run the full suite and push with the plain push the prompt gives;
  4. never rebase or force-push.
- [ ] The Rework prompt in the scheduler keeps its plain push, and adds one clause pointing at that step when the pull request is not mergeable. If that is not known when the prompt is built, the skill covers it alone and the prompt stays as it is.
- [ ] The `code-review` skill's conflict request tells the author to merge the base, so a Reviewer's comment and the author's skill agree.
- [ ] A scenario test (the `testgitea::` tier, the Rework flow's existing tests) covers it:
  - two pull requests touch the same lines, and one merges;
  - the other's Rework, from a fake Pi that follows the skill's steps, merges `origin/main`, pushes with the plain push, and the pull request becomes mergeable;
  - pushing a rebase without `--force` is refused.

  If the fake Pi cannot follow skill text, test the git side only: the merge and the plain push succeed, and the rebase plus the plain push is refused.
- [ ] Decide whether the force-push allowance on `**` still earns its place once Rework never rebases. If nothing else needs it, remove it from the rule and say so in the Notes. If something does, say what.
