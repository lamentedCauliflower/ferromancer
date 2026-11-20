# 79: Gitea enforces that every requested reviewer reviews

**What to build:** Gitea itself refuses a merge while a requested reviewer Agent hasn't reviewed, as ADR 0002 intends. Today the standard `main` rule has `required_approvals` 1, so the first reviewer's approval already makes the PR mergeable. Reviewers running in series (ticket 24) is enforced only by the prompt telling earlier reviewers not to merge. Gitea's branch protection has `block_on_official_review_requests` (`modules/structs/repo_branch.go:63`): with it on, a merge is blocked while official review requests are pending. Reviewers in the approvals whitelist (`role-reviewer`) are official, and their request stays pending until they review. Found reviewing ticket 24.

**Blocked by:** 24 (Reviewers run in series)

**Status:** ready-for-agent

- [ ] The standard protection rule (ticket 68's `protect()`) sets `block_on_official_review_requests: true`, and drift is corrected as for the other fields
- [ ] A VM test with two requested reviewers: the first reviewer's merge attempt after approving is refused by Gitea, and the last reviewer's merge succeeds
- [ ] Merging still works with a single requested reviewer, and the review flow from tickets 23 and 24 passes
- [ ] Confirm in Gitea's source which reviews count as official here, and record it in the commit
