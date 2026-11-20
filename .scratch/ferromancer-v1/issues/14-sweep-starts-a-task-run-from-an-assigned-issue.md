# 14: Sweep starts a Task Run from an assigned issue

**What to build:** The scheduler sweeps Gitea every 60s. An open issue assigned only to an Agent, with no open blockers and no Claim, is Runnable. Ferromancer takes a Claim, seeds the Workspace with a clone at the default branch and the Agent's Gitea credentials, posts a 'Run started' comment, and starts the Task Run. The first prompt names the item, the trigger kind and the link.

**Blocked by:** 08 (Declare agents and create their Bot accounts), 13 (Run supervisor with Workspace pool)

**Status:** done

- [x] The Runnable evaluator is a pure function with unit tests for the issue rule: open, single Agent assignee, zero open blockers (closed blockers ignored), no Claim
- [x] At most one Run holds a Claim on an item, and the Claim is released when the Run ends
- [x] The Workspace contains the repo cloned and `gt` and git authenticated as the Agent, with no token in clone URLs (`gt` by `GITEA_TOKEN` and `GITEA_CLI_HOST` in the Run's environment, git by a credential helper that reads the same variable, ticket 89)
- [x] A start comment linking to the Run appears on the issue
- [x] A VM test: assign an issue to an implementer, the fake Pi comments, and the Run is recorded and the Claim released
