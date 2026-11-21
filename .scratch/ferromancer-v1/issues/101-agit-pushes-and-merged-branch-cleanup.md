# 101: AGit pushes and merged branch cleanup

**What to build:** Ticket 92 enforces "reviewers never push" with a protected-branch rule on `**` whose push whitelist is the Operator, implementers and owners. Two gaps remain. (1) Gitea's AGit flow (`git push origin HEAD:refs/for/main`) needs only pull request access, not branch push, so a reviewer (or a planner, which must not open pull requests) may still open a pull request that way; Role limits are meant to be enforced by Gitea. (2) No branch can be deleted while the `**` rule stands, so merged pull request branches pile up forever and Gitea's "delete branch after merge" fails. Found reviewing ticket 92.

**Blocked by:** 92 (Reviewer fixes get a second pair of eyes)

**Status:** ready-for-agent

- [ ] Find in the Gitea source whether AGit can be disabled per repo or instance (e.g. `[git] DISABLE_PUSH_CREATE`-like settings, or the AGit `refs/for` handling in the pre-receive hook) or restricted to users who can push; apply the smallest Gitea-level rule, or record why none exists
- [ ] A VM test: a reviewer's and a planner's AGit push are refused, an implementer's normal pull request still works
- [ ] Merged pull request branches are deleted (by the merging reviewer via `delete_branch_after_merge` or by Ferro's sweep as the Operator), without loosening who can push; a VM test shows the head branch gone after a merge
