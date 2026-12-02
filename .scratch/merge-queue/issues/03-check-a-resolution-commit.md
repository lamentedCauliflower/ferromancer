# 03: Ferromancer tells an acceptable Resolution commit from any other push

**What to build:** A Resolution's commit merges without review ([ADR 0005](../../../docs/adr/0005-conflicts-resolved-unreviewed-in-the-merge-queue.md)). Before Ferromancer merges one, it must therefore check that the pull request's new head carries the conflict's resolution and nothing else. This ticket builds that check on its own. Ticket 04 calls it when a Resolution ends, and ticket 05 quotes its rejection in a Hand-back.

The check takes the approved head, the base head and the new head. It accepts the new head or rejects it with a reason.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] It accepts only a single merge commit whose parents are exactly the approved head (first) and the base head (second). That is what `git merge origin/<base>` makes on the pull request's head. It rejects extra commits, a missing commit, any other parent, and a commit that is not a merge.
- [ ] Every path that git's automatic merge of the approved head and the base settled without a conflict must be identical in the new head's tree to the automatic result, content and mode. No path may be added or removed outside the conflicted paths. The conflicted paths may hold anything.
- [ ] A rejection names its cause (the parent that is wrong, or each path that differs) in plain words that a Hand-back comment can quote as they are.
- [ ] It runs in the backend, with no Workspace and no network beyond Gitea. Decide how it reads the commits (a fetch into a scratch bare repository, or Gitea's repository on disk read-only) and say why in the Notes. Whatever it creates is cleaned up after each check.
- [ ] Tests on fixture repositories, one case each:
  - accepted: a resolution that keeps both sides;
  - accepted: a resolution that takes one side of a conflicted file whole;
  - rejected: an extra edit in a file that merged cleanly;
  - rejected: a new file;
  - rejected: a deleted file;
  - rejected: a mode change outside the conflicted files;
  - rejected: a resolution followed by a second commit;
  - rejected: a merge of an older base;
  - rejected: swapped parents;
  - rejected: a single-parent commit.
