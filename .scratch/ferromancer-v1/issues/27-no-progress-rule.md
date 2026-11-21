# 27: No-progress rule

**What to build:** When a Task Run ends with its item still Runnable, the same Agent is not triggered on that item again until someone other than that Agent changes it. Interrupted Runs are exempt.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** done

- [x] The evaluator has unit tests: an item changed only by the Agent is not Runnable, and one changed by another actor is
- [x] A VM test: a fake Pi that only comments doesn't loop, and an Operator comment re-triggers it
- [x] Progress marks are recorded per Agent and item

## Notes

- `progress_marks (agent, repo, issue, seen)`, migration 0013. `seen` is the newest timeline event id (Gitea's `/issues/{n}/timeline`, for pull requests too) at the end of the Run. Ids are comment-table ids, so they order events finer than the second (no same-second race, unlike the review time in the Rework trigger).
- The evaluator takes the marks and each item's `events` ((id, actor)). With a mark, an (Agent, item) is Runnable only when an event newer than the mark has an actor other than that Agent. It applies to all three triggers. `Runnable.seen` is the value a new mark records.
- A mark is recorded only when the item is still Runnable for the Agent at the Run's end: `scheduler::mark_progress` re-reads the item's repo, runs the evaluator without marks or the Run's own Claim, and upserts `seen`. It runs before the Claim is released. An item the Run left closed, blocked, parked, reviewed or reassigned gets none, so the `flow` check is unaffected, and a blocker closing later (which adds no event to the blocked item) still wakes it. An Agent paused by the cost cap is not Runnable then, so no mark either. A failed Gitea read leaves no mark and is logged: the item may run once more.
- `runnable::leaves_mark(state)`: `succeeded`, `failed` and `timed_out` leave a mark; `interrupted` (restart, ticket 35) never does. (Superseded by ticket 42: `cancelled` now leaves a mark too, so a cancelled item waits for someone else's change instead of re-running at once.) A timed-out Run is not interrupted: the spec and glossary only exempt interrupted Runs, and the Agent used its whole time without changing the item. Ticket 35's recovery marks Runs without calling this, and a stale older mark is always below the event that started the Run, so such an item stays Runnable.
- Ferro acts on Gitea as the Operator's own user, so anything it did there as that user would count as the Operator's change. It posts on items only with the Agent's token (the Run started comment), which never counts for that Agent. Edits of an existing comment or an issue body add no timeline event, so they do not wake an item.
- Test: `sweep` ends with repo `quiet`: `dev` only comments on its issue, three sweeps start nothing more, an Operator comment starts exactly one more Run, then three more sweeps start none.
