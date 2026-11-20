# 86: Sweep reads Claims first; merges into other branches

**What to build:** Two gaps left by ticket 84's fix.

1. The sweep reads Gitea before it reads the Claims. A Run that ends (item changed, Claim released) between the two reads is judged on Gitea state from before its own changes, with no Claim to stop it, so the same Agent can get a duplicate Run on that item. Same class of bug as 84; not yet seen failing. Read the Claims (and live Runs) first, then Gitea, so any Claim missing from the read belongs to a Run whose changes the Gitea read already shows.
2. Gitea closes `Closes #n` issues only when the pull request merges into the repo's default branch. Since 84, a merged closing pull request keeps its issue unrunnable until the issue closes, so a "Closes #n" pull request merged into any other branch leaves that issue asleep forever, silently. Decide from the spec: either only count closing pull requests that target the default branch (as Gitea does), or treat that state as an Escalation to the Operator.

Found reviewing ticket 84.

**Blocked by:** 84 (Flow check flake under load)

**Status:** done

- [x] The sweep takes its Claim snapshot before reading Gitea, with a comment saying why the order matters
- [x] A unit or VM test shows a Run ending between the reads doesn't cause a duplicate (or a code-level argument in the ticket if no test can force the window)
- [x] A closing pull request merged into a non-default branch never leaves its issue unrunnable without the Operator seeing it; a VM test in `sweep` covers it

## Notes

- Read order, now: Claims, then progress marks, last Run starts and unavailable Agents, then Gitea. A Run ends as: Pi settles (every Gitea write of the Run is done), `runs` row ended, progress mark written, Claim deleted (`supervisor::launch`). So a Claim missing from the snapshot was deleted before the Claims read, hence after the Run's Gitea changes and its mark, and the later marks and Gitea reads see both. A Claim deleted after the snapshot only holds its item back one more sweep. Marks must follow Claims: read before them, a Run ending between the two reads would show no Claim and no mark. `last_runs` and `unavailable` are only written by a Run's own start (Task Runs start only from the sweep) and by the cost cap during the Run, so their order does not matter. Escalations are stateless (no table), so there is nothing to race: the reassignment itself is what stops a repeat.
- No test forces the window: the evaluator is pure and takes its snapshots as arguments, so a unit test could only show that it trusts them, and the order lives in the I/O of `sweep`. The argument above stands in for it; the comment in `scheduler::sweep` carries it.
- Part 2, the premise did not hold, so no code change: the first try was option (a) (count only closing pull requests into the default branch), and its VM test showed that Gitea in this repo closes the issue when a "Closes #n" pull request merges into a non-default branch too (the pull request body's keyword; only a keyword in a plain push's commit message is limited to the default branch). Such an issue leaves the listing at the merge like any other, so it never sits unrunnable. Option (a) would also have reopened ticket 84's window for a stacked pull request, so `closing_pulls` is unchanged and still counts every closing pull request. The `sweep` check now merges a closing pull request into a non-default branch and asserts that Gitea closes the issue, so a Gitea that stops doing so fails there first. Not covered: an issue whose only closing keyword is in a commit message, which makes no `pull_ref` on a pull request's timeline in the first place.
