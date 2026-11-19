# 39: Run list with filters

**What to build:** The Operator sees a paginated list of current and past Runs, filterable by Agent, state and repository, with trigger kind, linked item, duration and cost.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue), 38 (Gitea OIDC login, admins only)

**Status:** ready-for-agent

- [ ] The API returns paginated Runs with filters
- [ ] The UI table shows Runs and filters by Agent, state and repository
- [ ] Lists with thousands of Runs stay responsive
- [ ] The 'Run started' comment on Gitea items links to the Run's absolute UI URL. Today it is a relative `/runs/{id}`, which Gitea resolves inside the repo page (found reviewing ticket 14)
