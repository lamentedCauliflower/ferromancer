# 28: Multiple-assignee Escalation

**What to build:** An item with more than one assignee is not Runnable. Ferromancer comments once ('multiple assignees not allowed') and assigns it to the Operator.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** done

- [x] The evaluator has unit tests for multiple assignees
- [x] A VM test: an issue with two Agent assignees starts no Run, gets exactly one comment, and ends up assigned to the Operator
- [x] The Escalation comment isn't repeated on later sweeps

## Notes

- "The Operator" in Gitea terms is the admin user Ferro creates at bootstrap (`ferromancer.operator.username`, `Gitea::operator`). Ferro holds only that user's password and the Agents' tokens, so the Escalation reassigns to it and comments as it. The comment is the Operator's own, not an Agent's.
- Applies to open issues and pull requests with more than one assignee, at least one an Agent (`runnable::escalations`). Several humans are not Ferro's business. Such an item is not Runnable at all, a pull request's pending review included, which waits until the Operator hands it back.
- `scheduler::escalate(repo, number, why)` does the action, for issues and pull requests (PATCH `issues/{n}`, whose `assignees` replaces the list). Ticket 26 reuses it with its own `why`.
- No repeat, no table: the reassignment goes first, and an item assigned to the Operator alone no longer qualifies. If the reassignment fails, nothing is commented and the next sweep retries both. If the comment fails after it, it is only logged and not retried: the reverse order would repeat the comment on every sweep while the reassignment kept failing. A later, new multi-assignment gets a new Escalation and comment.
- No-progress (ticket 27): Ferro's comment and reassignment are events by the Operator's user. Nobody else is assigned then, so no Agent is triggered. When the Operator assigns one Agent, that is itself an event by someone other than the Agent, so the item is Runnable as usual even with an older mark.
- Test: `sweep` ends with repo `multi`: an issue and a pull request each assigned to `dev` and `boss` start no Run, get exactly one comment each over several sweeps and end up assigned to `op` alone; then the Operator assigns the issue to `dev` and exactly one Run starts.
