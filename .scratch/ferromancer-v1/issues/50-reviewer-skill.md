# 50: Reviewer skill

**What to build:** Ferromancer's code-review skill for reviewers. It covers a standards review and a spec-against-ticket review. The reviewer then approves, requests changes, or pushes small fixes itself, and merges when its approval satisfies the requirement.

**Blocked by:** 17 (Package skills and extensions)

**Status:** ready-for-agent

- [ ] The skill reviews against both repo standards and the linked ticket
- [ ] The outcome is always a formal Gitea review (approve or request changes)
- [ ] The reviewer merges only when its approval meets the required count
- [ ] Fix commits pushed by the reviewer are described in the review
- [ ] A merge refused with 405 "Please try again later" (Gitea re-checking mergeability after a push or rule change on the base branch) is retried after a short wait, not reported as a failure (found reviewing ticket 71). Only that message is retried: 405 "There are official review requests" (ticket 79) means other reviewers still have to review, so the reviewer approves and stops without merging
- [ ] A VM test with two reviewers in series: the second requests changes, the implementer's Rework runs ticket 49's re-request block (`gt pr review cancel-request` then `request`), and the reviewers then review again in the ticket's order and the last one merges (ticket 49 only exercised one reviewer) (found reviewing ticket 49)
