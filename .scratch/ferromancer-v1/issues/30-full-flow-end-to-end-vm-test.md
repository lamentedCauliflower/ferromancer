# 30: Full-flow end-to-end VM test

**What to build:** One VM test exercises the whole delivery flow with scripted fake-Pi Agents. The owner files a PRD issue to the planner. The planner files two blocked tickets, makes the PRD blocked by them, and assigns implementers. Implementers open pull requests. Reviewers merge. Dependent tickets unblock. The PRD returns to the planner, who closes it.

**Blocked by:** 22 (Park issues with an open closing PR), 24 (Reviewers run in series), 25 (Rework trigger)

**Status:** done

- [x] The test passes from a clean Ferro with four Agents, one per Role
- [x] The second ticket's Run starts only after the first ticket's pull request merges
- [x] The planner gets a Run on the PRD only after both tickets are closed
- [x] Total Runs equal the expected count, with no duplicates

**Done:** `.#checks.x86_64-linux.flow` (`nix/boot-test/flow.py`; every Run plays `nix/boot-test/flow-pi.py`, which acts by git's `user.name` and the state of Gitea). Only boss, plan, dev and rev exist (`mk`'s new `only`). The Operator files an idea assigned to boss; the Runs, asserted in order: boss:issue:1 (files the PRD #2 for plan), plan:issue:2 (files tickets #3, #4, blocks #4 on #3 and the PRD on both, assigns dev last), dev:issue:3 (pull #5), rev:review:5 (approve, merge), dev:issue:4 (pull #6), rev:review:6, plan:issue:2 (closes the PRD): 7 Runs, no duplicates after three more sweeps. Ticket 27's no-progress rule is not built: nothing here depends on it, as every Run leaves its item closed, blocked or parked.
