# 04: The Merger resolves a conflicted queue front

**What to build:** When the front of a Merge Queue conflicts with its base, Ferromancer starts a Resolution: a Task Run of the Merger. The Run merges the base into the pull request, resolves the conflicts and pushes. Ferromancer checks the commit (ticket 03) and merges it at once. Meanwhile nothing else in that repository merges, so the base cannot move under the Resolution. This replaces ticket 01's Escalation of a conflicted front.

**Blocked by:** 01 (Ferromancer merges approved pull requests from a per-repo Merge Queue), 02 (Declare the Merger), 03 (Ferromancer tells an acceptable Resolution commit from any other push)

**Status:** ready-for-agent

- [ ] A conflicted front is Runnable for the Merger, with the trigger `resolve`. It behaves like any Task Run:
  - it takes a Claim;
  - it respects the Merger's caps, pause and health;
  - it costs against the Merger's daily cap;
  - the web interface lists it with its trigger.

  While it cannot start, the repository waits.
- [ ] While a Resolution of a repository's front is live, Ferromancer merges nothing else in that repository. The pull request stays at the front even though the Merger's push moves its head away from the approved commit.
- [ ] The Resolution's prompt names:
  - the pull request and its base;
  - the approved head it starts from;
  - the plain push to its branch (`git push origin HEAD:'<branch>'`, checked as the Rework prompt checks it);
  - the deadline, as other Task Runs get.
- [ ] A new builtin skill, `resolve`, is a default skill of whichever Agent is the Merger, in addition to its Role's skills. Its steps:
  1. Fetch, and merge `origin/<base>` into the detached approved head.
  2. Resolve each conflict so that both sides' intent survives, editing only the conflicted files.
  3. Run the repository's full suite.
  4. Make one merge commit and push it plain.
  5. Comment what was resolved, and how.

  It never rebases, force-pushes or adds a second commit. When it cannot resolve the conflict, it comments why and stops without pushing. Ticket 05 turns that into a Hand-back; until then the pull request is Escalated.
- [ ] When the Resolution's Run ends `succeeded`, Ferromancer acts at once, without waiting for the next sweep:
  - **The check accepts the head:** it merges the pull request with the Operator's token, matching that head.
  - **The base moved after the Resolution started** (only possible when the Operator merged by hand): it Escalates. The pushed merge commit cannot be undone without a force-push.
  - **No new commit, or the check rejects it:** it Escalates with a comment that quotes the Merger's reason or the check's. Ticket 05 turns this into a Hand-back.
- [ ] A `failed` or `timed_out` Resolution is Escalated with a comment. An `interrupted` or `cancelled` one starts again, as any Run does.
- [ ] Once a pull request is Escalated, it leaves the queue (it is assigned to the Operator) and the next one moves up.
- [ ] Docs: `docs/agents.md` describes Resolutions and what the Merger is trusted with. The `ferro` skill names the trigger.
- [ ] Scenario tests (the `testgitea::` tier, with a fake Pi that follows the `resolve` skill's own commands, as ticket ferromancer-v1/137's test does):
  - two pull requests conflict and the first merges;
  - the second's Resolution pushes a merge commit, and Ferromancer merges it;
  - a third approved pull request, which merges cleanly, waits until then;
  - a Resolution that also edits a cleanly merged file is not merged, and is Escalated with the check's reason;
  - a failed Resolution is Escalated, and the next pull request merges.
