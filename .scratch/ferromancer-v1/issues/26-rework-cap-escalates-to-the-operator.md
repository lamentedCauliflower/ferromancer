# 26: Rework cap escalates to the Operator

**What to build:** After three Rework cycles on a pull request, it is no longer Runnable. Ferromancer comments once and assigns it to the Operator.

**Blocked by:** 25 (Rework trigger)

**Status:** done

- [x] The evaluator has unit tests for the cap boundary
- [x] A VM test: the fourth request-changes leads to one Escalation comment and assignment to the Operator, with no further Runs
- [x] Re-assigning back to the implementer by the Operator resumes normal behaviour
- [x] Interrupted Runs (ticket 35) count neither toward the Rework cap nor as the last Run a Rework is measured from; a unit test covers the `last_runs` exclusion ticket 35 added without a test (found reviewing ticket 35)

## Notes

- A Rework cycle is a request-changes review answered by a Rework Run (spec: the cap is checked in the Rework trigger, "the Rework count is below the cap of 3"). It is counted from the `runs` table, not a counter: `runnable::reworks` is the number of Task Runs with trigger `rework` on the pull request whose state is not `interrupted` and that started after `Pull::operator_assigned`. Any other final state (succeeded, failed, timed_out, cancelled, and one still running) used its cycle. Nothing can drift, and a restart loses nothing.
- Cap boundary: `REWORK_CAP` is 3. With two Rework Runs counted the third request-changes still starts a Rework; with three, the fourth does not. Such a pull request is not Runnable at all (a pending review of it does not start either) and `runnable::rework_capped` lists it for `scheduler::escalate`, which reassigns to the Operator and then comments once ("Rework cap reached (3 cycles) ..."). It needs no Claim on it and a Rework due (single implementer assignee, latest official review requests changes, newer than that Agent's last Run). After the reassignment the pull request no longer qualifies, so nothing repeats and there is no table.
- Reset: `operator_assigned` is the newest timeline `assignees` event by the Operator's user that adds an assignee (the Escalation's own reassignment is one, and so is the Operator handing the pull request back), read from the timeline the sweep already fetches. When the Operator assigns the implementer again the count starts from zero and the still-newer request-changes starts a Rework as usual; three more cycles Escalate again. The comparison is `started > operator_assigned` in whole seconds, so a Run in the very second of the reassignment is not counted (the budget errs larger, never smaller). The Operator assigning an Agent at any other time also resets the count; that is intended ("a change by the Operator").
- Interrupted Runs (ticket 35): the `last_runs` fold moved from SQL into `runnable::last_runs` over `PastRun` rows (`scheduler::past_runs` reads every Task Run each sweep, with a `ponytail:` note) so that the exclusion has a unit test (`last_run_skips_interrupted_runs`), which also shows an interrupted Run neither suppresses a Rework nor counts toward the cap (`rework_cap`).
- Unit tests: `rework_cap`, `operator_assigning_gives_a_fresh_rework_budget`, `last_run_skips_interrupted_runs` (runnable), `operator_assigned_is_the_latest_assignment_by_the_operator` (scheduler).
- VM test: `sweep` ends its Rework section with repo `cap`: `rev` always requests changes, `dev`'s Rework pushes an empty commit and asks again. After rev, dev, rev, dev, rev, dev, rev (7 Runs) the pull request is assigned to `op` alone with one cap comment and no further Run over several sweeps; the Operator assigning `dev` starts a fourth Rework Run, and the pull request is then closed.
