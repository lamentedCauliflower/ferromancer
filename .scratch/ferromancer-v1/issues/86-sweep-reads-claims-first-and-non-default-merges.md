# 86: Sweep reads Claims first; merges into other branches

**What to build:** Two gaps left by ticket 84's fix.

1. The sweep reads Gitea before it reads the Claims. A Run that ends (item changed, Claim released) between the two reads is judged on Gitea state from before its own changes, with no Claim to stop it, so the same Agent can get a duplicate Run on that item. Same class of bug as 84; not yet seen failing. Read the Claims (and live Runs) first, then Gitea, so any Claim missing from the read belongs to a Run whose changes the Gitea read already shows.
2. Gitea closes `Closes #n` issues only when the pull request merges into the repo's default branch. Since 84, a merged closing pull request keeps its issue unrunnable until the issue closes, so a "Closes #n" pull request merged into any other branch leaves that issue asleep forever, silently. Decide from the spec: either only count closing pull requests that target the default branch (as Gitea does), or treat that state as an Escalation to the Operator.

Found reviewing ticket 84.

**Blocked by:** 84 (Flow check flake under load)

**Status:** ready-for-agent

- [ ] The sweep takes its Claim snapshot before reading Gitea, with a comment saying why the order matters
- [ ] A unit or VM test shows a Run ending between the reads doesn't cause a duplicate (or a code-level argument in the ticket if no test can force the window)
- [ ] A closing pull request merged into a non-default branch never leaves its issue unrunnable without the Operator seeing it; a VM test in `sweep` covers it
