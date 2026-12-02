# Conflicts are resolved in the Merge Queue, and the resolution merges unreviewed

A pull request that conflicted with its base used to go back to its author for a Rework, then back through review, and the base often moved again during that time, so the cycle repeated. Now Ferromancer merges approved pull requests itself, one at a time per repository. When the pull request at the front conflicts, the Merger's Resolution merges the base into it and that commit merges without review. Nothing else in the repository merges meanwhile, so the base cannot move under the Resolution.

This is a deliberate hole in [ADR 0002](0002-roles-enforced-by-gitea.md). Gitea cannot tell a conflict resolution from new code, so Ferromancer limits what an unreviewed commit can carry instead. It merges a resolved pull request only when its new head is a single merge commit whose parents are exactly the approved head and the current base. Every file that git's automatic merge resolved must also be identical to that automatic result. A Resolution that needs to change anything else is handed back to the author, and that change goes through review.

## Considered Options

- **Rework and re-review** (the old way): every change is reviewed, but the repeated conflicts were the problem this ADR solves.
- **Trust the Merger's prompt, with an audit comment**: no check, but a Merger that ignores its prompt could slip any change into `main`.
- **A fifth `merger` Role**: its Gitea rights would equal an implementer's, because Ferromancer, not the Merger, presses merge.

## Consequences

- Agents no longer merge: the reviewer team is off `main`'s merge whitelist, and Ferromancer merges with the Operator's token without `force_merge`, so Gitea still enforces the reviewer's approval.
- A conflict whose fix touches a file that merged cleanly (base renamed a function called from another file) cannot be resolved unreviewed and goes back to the author.
- Semantic conflicts that merge cleanly are not caught. That was already true before this change, because a Ferro has no CI.
