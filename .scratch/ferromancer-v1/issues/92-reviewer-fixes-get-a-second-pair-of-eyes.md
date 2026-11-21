# 92: Reviewer fixes get a second pair of eyes

**What to build:** Ticket 50's code-review skill lets a reviewer push small fixes to the pull request branch (the spec allows it), then approve and, if last, merge. Branch protection is `required_approvals: 1`, `block_on_official_review_requests`, no `dismiss_stale_approvals`. So code a reviewer pushes is merged having been reviewed only by its own author, and an earlier reviewer's approval stays on a head it never saw. That cuts against "no Agent can exceed the permissions of its Role" and the point of review. Found reviewing ticket 50.

**Decision (Operator, 2026-11-21): (a).** Reviewers never push; they request changes and the author's Rework makes the fix. Options considered:
- (a) Reviewers never push: they request changes and the author's Rework makes the fix (recommended: smallest, no new rules; drop the push step from the skill and the spec's allowance).
- (b) Keep reviewer pushes, but turn on `dismiss_stale_approvals` and have the pushing reviewer re-request every earlier reviewer and never merge its own pushed commits (another reviewer, or the Operator, must approve after the push).
- (c) Keep as is, and record in the spec that a reviewer's small fix is trusted without further review.

**Blocked by:** 50 (Reviewer skill)

**Status:** ready-for-agent

- [ ] The decision is recorded in the spec and `GLOSSARY.md` where it touches Review
- [ ] Branch protection, the code-review skill and the reviewer prompt match it
- [ ] A VM test shows the chosen rule: (a) the skill pushes nothing; (b) a reviewer's push dismisses earlier approvals and the merge waits for another approval; (c) no change beyond the spec note
