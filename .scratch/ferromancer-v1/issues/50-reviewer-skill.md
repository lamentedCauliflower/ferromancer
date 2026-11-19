# 50: Reviewer skill

**What to build:** Ferromancer's code-review skill for reviewers. It covers a standards review and a spec-against-ticket review. The reviewer then approves, requests changes, or pushes small fixes itself, and merges when its approval satisfies the requirement.

**Blocked by:** 17 (Package skills and extensions)

**Status:** ready-for-agent

- [ ] The skill reviews against both repo standards and the linked ticket
- [ ] The outcome is always a formal Gitea review (approve or request changes)
- [ ] The reviewer merges only when its approval meets the required count
- [ ] Fix commits pushed by the reviewer are described in the review
