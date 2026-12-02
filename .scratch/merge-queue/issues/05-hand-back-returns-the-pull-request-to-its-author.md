# 05: A Hand-back returns the pull request to its author

**What to build:** Sometimes the Merger cannot resolve a conflict without a design decision, or its commit fails the check (ticket 03). Either way the pull request goes back to its author as a Hand-back. The author's Rework makes the change, and that change goes through review again before the pull request rejoins the Merge Queue. Only a conflict that can be resolved within the conflicted files ever merges unreviewed.

**Blocked by:** 04 (The Merger resolves a conflicted queue front)

**Status:** ready-for-agent

- [ ] Two cases are a Hand-back, replacing ticket 04's Escalation of them:
  - a Resolution ends `succeeded` with no new commit on the head;
  - it ends `succeeded` with a commit that the check rejects.

  A failed or timed-out Resolution, and a base that moved under it, are still Escalated.
- [ ] On a Hand-back, Ferromancer dismisses every standing approval on the pull request with the Operator's token. The dismissal message links the Merger's last comment, or quotes the check's rejection. The pull request leaves the queue and the next one moves up.
- [ ] A Rework of the author is due after a Hand-back that is newer than the author's last Run, exactly as after a review that requests changes:
  - it is read so that a restart loses nothing (from Gitea, or the `runs` table as the Rework count is; say which in the Notes);
  - it counts toward the Rework cap, and at the cap the pull request is Escalated as now.
- [ ] The Rework prompt says whether a reviewer requested changes or the Merger handed the pull request back.
- [ ] The `implement` Rework's merge-base step now runs after a Hand-back only:
  - it merges the base and makes the change the Hand-back comment describes;
  - a commit that the check rejected stays on the branch (nothing force-pushes), so the Rework builds on it or reverts it, and the reviewers see it in the diff.

  The step is no longer triggered by a review that names a conflict, or by `mergeable` reading `false`.
- [ ] After a Hand-back no reviewer has requested changes, so the Rework asks for review again itself: from the ticket's `## Reviewers` in their order, or from the pull request's earlier approvers when there is no ticket.
- [ ] The `resolve` skill says when to hand back instead of pushing, and that the comment names the decision the author must make. The three cases:
  - keeping both sides would change what either one does (choosing between two behaviours, or changing an interface one side relies on);
  - the resolution needs an edit in a file that merged cleanly;
  - the suite is red and cannot be made green within the conflicted files.
- [ ] Scenario tests (the `testgitea::` tier):
  - the Merger hands back (a fake Pi that comments and does not push): the approvals are dismissed, the pull request leaves the queue, the author's Rework starts, and its re-request starts the reviewers in order;
  - a rejected commit becomes a Hand-back whose message quotes the check;
  - Hand-backs count toward the Rework cap, and the one after the cap is Escalated;
  - a restart between a Hand-back and its Rework still starts the Rework.
