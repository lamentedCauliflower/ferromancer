# 07: A Resolution that pushed but was never acted on is settled by the sweep

**What to build:** Ferromancer acts on a Resolution when its Run ends (`scheduler::resolved`, ticket 04): it checks the Merger's commit (ticket 03), then merges it, hands it back (ticket 05) or Escalates. Two paths skip that after the Merger has already pushed:
- **The backend restarts mid-Run.** `Supervisor::recover` marks the Run `interrupted` and releases every Claim, and `resolved` never runs.
- **The Run ends `interrupted` or `cancelled`.** This happens when the Operator cancels it, or when the Merger runs out of usage. `resolved` returns at once, expecting the Resolution to start again.

Either way, the pull request's head is now the Merger's merge commit, its approval is on the head before that, and it has no Claim. So it is out of its Merge Queue (`runnable::queued`). Nothing merges it, hands it back or Escalates it, and the next pull request in the queue merges ahead of it. It waits for a person. Nothing unsafe merges, so this is a liveness gap. Found reviewing tickets 04–05 (their Notes describe the restart case).

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The sweep recognises an unsettled Resolution from Gitea and the `runs` table alone (ADR 0004): an open pull request whose completing approval is on a commit other than its head, whose head is a merge commit with that approved commit as its first parent, and whose latest Run on it is a `resolve` Run that is no longer live. An author's own push after approval must not be caught, and that includes an author's own merge of the base, which has the same shape. Choose the exact rule, and say in the Notes what tells the two apart (the `resolve` Run in `runs`, the commit's committer, or both).
- [ ] Such a pull request stays at the front of its queue, as one with a live Resolution's Claim does, so nothing behind it merges first.
- [ ] The sweep acts on it exactly as `resolved` does for a `succeeded` Run: merge an accepted commit, hand back a rejected one, Escalate when the base moved. One code path shared with `resolved`, not a copy of `settle`.
- [ ] An `interrupted` or `cancelled` Resolution that pushed nothing still starts again, as now.
- [ ] Scenario tests (the `testgitea::` tier, beside ticket 04's):
  - a restart after the Merger's push, before Ferromancer acts: the pull request merges (an accepted commit), and the next pull request merges after it, not before;
  - a Resolution cancelled after its push is settled the same way;
  - an author's push after approval, including a merge of the base, still keeps its pull request out of the queue until it is approved again.
