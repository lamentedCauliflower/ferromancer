# 22: Park issues with an open closing PR

**What to build:** An issue is not Runnable while an open pull request that closes it (`Closes #n`) exists. The work continues on the pull request. When that pull request merges, Gitea closes the issue.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] The evaluator has unit tests showing an issue with an open closing pull request is not Runnable
- [ ] When that pull request is closed without merging, the issue becomes Runnable again
- [ ] A VM test: a comment on a parked issue starts no Run
