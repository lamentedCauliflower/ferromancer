# 48: Planner skill

**What to build:** Ferromancer's to-tickets skill for planners. It posts the plan as a comment, files vertical-slice tickets with native blocked-by links and a single implementer assignee each, names each ticket's required reviewers, and makes the PRD blocked by every ticket while keeping it assigned to the planner. It also covers the verify-and-close step when the PRD unblocks.

**Blocked by:** 17 (Package skills and extensions)

**Status:** ready-for-agent

- [ ] Tickets use Gitea's native dependencies, not text-only 'Blocked by' lines
- [ ] Each ticket is assigned to exactly one implementer, and assignment replaces rather than adds
- [ ] The PRD ends up blocked by all its tickets
- [ ] The skill covers the verify-and-close or follow-up-tickets step when the PRD unblocks
