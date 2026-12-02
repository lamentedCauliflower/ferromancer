# 01: Ferromancer merges approved pull requests from a per-repo Merge Queue

**What to build:** Reviewers stop merging. A pull request whose review is complete joins its repository's Merge Queue, and Ferromancer merges each queue's front itself, one pull request at a time per repository. The design is in [ADR 0005](../../../docs/adr/0005-conflicts-resolved-unreviewed-in-the-merge-queue.md), and the terms (Merge Queue, Merger, Resolution, Hand-back) are in the glossary.

How it works today:
- The last reviewer in a series merges with `gt pr merge --match-head-commit`. It knows it is last from its first message (the scheduler's `later` count) and from the ticket's `## Reviewers` list.
- A conflict makes the reviewer request changes. The author's Rework merges the base, then the pull request goes back through review. By then the base has often moved again, so the cycle repeats.

This ticket moves the merge into the sweep. Ticket 04 has the Merger resolve conflicts. Until then, a conflicted front is Escalated.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Each sweep derives every repository's Merge Queue from Gitea alone (ADR 0004: nothing to store, so nothing to drift). A pull request is in the queue when all of these hold:
  - it is open and not a draft;
  - it is not assigned to the Operator;
  - no review request is open on it;
  - no reviewer's latest review requests changes;
  - its completing approval (the latest approval from the reviewer team that has not been dismissed) was given on its current head commit.

  A push after that approval takes the pull request out of the queue until it is approved again. The queue is ordered by when the completing approval was submitted, oldest first. All of a repository's base branches share one queue.
- [ ] The queue is derived by a pure function next to the Runnable evaluator. Unit tests cover each entry condition, the order, and the one-queue-per-repository grouping.
- [ ] The sweep merges each queue's front through Gitea's merge, using the Operator's token without `force_merge`, so Gitea still enforces the reviewer approval and the open review requests:
  - it matches the head commit the approval was given on, as the reviewer's merge does now;
  - it deletes the head branch the way a reviewer's merge does now (the repo default, ADR 0002's patch).
- [ ] When Gitea refuses the merge:
  - **405 "Please try again later"** (Gitea is re-checking mergeability): the pull request stays at the front for the next sweep.
  - **Conflicts with its base** (`mergeable: false`): it is Escalated with a comment saying so. Ticket 04 replaces this with a Resolution.
  - **Any other refusal:** it is Escalated with a comment that quotes the refusal.

  An Escalated pull request is assigned to the Operator, so it leaves the queue and the next one moves up.
- [ ] A repository's next pull request never merges ahead of its front.
- [ ] Branch protection on `main`:
  - the reviewer team leaves the merge whitelist, and the Operator stays on it;
  - the approval whitelist stays the reviewer team;
  - a repository protected before this change converges on the next pass.

  A test shows that a reviewer's own merge is refused.
- [ ] Prompts and skills say that a reviewer approves or requests changes, and that Ferromancer merges:
  - the `review` skill loses its merge step and its conflict cases (a reviewer judges the diff, not whether it merges);
  - the reviewer prompt drops its merge rules;
  - the base and owner prompts no longer say reviewers merge;
  - the scheduler's review prompt drops "merge the pull request" and "the last reviewer merges", and the `later` count goes if nothing else reads it;
  - the `## Reviewers` lists in the `implement` and `to-tickets` skills say the order reviewers review in, not who merges.

  A grep for "merge" over the prompts and skills finds no Agent told to merge. The `implement` Rework's merge-base step stays for now (ticket 05 rewrites it).
- [ ] Docs say that no Agent merges and that the Merge Queue merges for them:
  - ADR 0002's merge whitelist and its reasoning;
  - in `docs/agents.md`, the Roles table and the bullet on who merges;
  - the `ferro` skill, and the README wherever it says reviewers merge.
- [ ] Scenario tests (the `testgitea::` tier, beside the review flow's existing tests) and the full-flow check cover:
  - an approval is merged by the sweep;
  - two approved pull requests in one repository merge in approval order;
  - a push after approval keeps a pull request out of the queue until it is approved again;
  - a conflicted front is Escalated, and the next pull request then merges.
