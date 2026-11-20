# 85: No-progress rule wakes on edits

**What to build:** Ticket 27's progress mark compares Gitea timeline event ids, and editing an issue's body or an existing comment adds no timeline event. So an Operator who answers a stalled Agent by rewriting the issue body (a common way to refine a PRD or ticket) or editing their comment never wakes the item, and it stays asleep with no sign why. Wake the item on such edits by someone other than the Agent too, e.g. by also storing the item's `updated_at` and comment `updated_at`s in the mark and checking who edited (Gitea records content history with the editor for body and comment edits). Found reviewing ticket 27.

**Blocked by:** 27 (No-progress rule)

**Status:** ready-for-agent

- [ ] An Operator edit of the issue body after a mark makes the item Runnable for that Agent again; an edit by the Agent itself does not
- [ ] The same for an edit of an existing comment
- [ ] Unit tests in `runnable.rs` and a VM test in `sweep` cover both
- [ ] If an editor can't be told apart for some edit kind, the ticket notes it and the Agent page or Run detail shows the item is waiting on someone else's change
