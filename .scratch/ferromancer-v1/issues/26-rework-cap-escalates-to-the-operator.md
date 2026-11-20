# 26: Rework cap escalates to the Operator

**What to build:** After three Rework cycles on a pull request, it is no longer Runnable. Ferromancer comments once and assigns it to the Operator.

**Blocked by:** 25 (Rework trigger)

**Status:** ready-for-agent

- [ ] The evaluator has unit tests for the cap boundary
- [ ] A VM test: the fourth request-changes leads to one Escalation comment and assignment to the Operator, with no further Runs
- [ ] Re-assigning back to the implementer by the Operator resumes normal behaviour
- [ ] Interrupted Runs (ticket 35) count neither toward the Rework cap nor as the last Run a Rework is measured from; a unit test covers the `last_runs` exclusion ticket 35 added without a test (found reviewing ticket 35)
