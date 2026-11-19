# 30: Full-flow end-to-end VM test

**What to build:** One VM test exercises the whole delivery flow with scripted fake-Pi Agents. The owner files a PRD issue to the planner. The planner files two blocked tickets, makes the PRD blocked by them, and assigns implementers. Implementers open pull requests. Reviewers merge. Dependent tickets unblock. The PRD returns to the planner, who closes it.

**Blocked by:** 22 (Park issues with an open closing PR), 24 (Reviewers run in series), 25 (Rework trigger)

**Status:** ready-for-agent

- [ ] The test passes from a clean Ferro with four Agents, one per Role
- [ ] The second ticket's Run starts only after the first ticket's pull request merges
- [ ] The planner gets a Run on the PRD only after both tickets are closed
- [ ] Total Runs equal the expected count, with no duplicates
