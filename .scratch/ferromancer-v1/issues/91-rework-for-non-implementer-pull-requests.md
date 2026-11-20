# 91: Rework for non-implementer pull requests

**What to build:** Ticket 47's domain-modeling skill has the owner commit glossary and ADR changes on a `docs/<slug>` branch with a pull request, because `main` takes no direct pushes. But Rework is defined as "a Task Run of the Implementer on its own pull request" (`GLOSSARY.md`), so if a Reviewer requests changes on the owner's pull request, nothing ever runs: it stalls silently. Found reviewing ticket 47.

**Decision (Operator, 2026-11-20): (a).** Rework applies to whichever Agent opened the pull request, of any Role. Options considered:
- (a) Rework applies to whichever Agent opened the pull request, of any Role (recommended: smallest change; the cap and Escalation from ticket 26 then cover it too);
- (b) owners don't open pull requests: docs changes go into the PRD and an implementer's ticket carries them;
- (c) docs pull requests are exempt from review (a protection rule for `docs/**`), which weakens "Gitea enforces Roles".

**Blocked by:** 47 (Owner skills)

**Status:** done

- [x] The decision is recorded in `GLOSSARY.md` (Rework) and the spec
- [x] A VM test: a request-changes review on an owner's pull request leads to a Rework Run of that owner, and the Rework cap (ticket 26) Escalates it like an implementer's
- [x] The owner skills and prompts match the decision

## Notes

- Author: the pull request's single assignee, when an Agent of any Role (`runnable::rework_due` takes `is_agent`, no longer an implementer predicate). Skills self-assign the pull requests Agents open, so this is the author and keeps the single-assignee rule; the pull request's `user` is not read. `Config::has_implementer` is gone. The cap and Escalation (`rework_capped`) use the same predicate; the Escalation comment says "the reviewer and the author".
- `GLOSSARY.md` (Rework) and the spec (story 40, Rework trigger) record the decision.
- Owner: `domain-modeling` now creates its `docs/<slug>` pull request with `--assignee @me` (it was unassigned, so nothing could start) and has a Rework section. It repeats the implement skill's re-request commands because the owner's bundle does not hold `implement`; `owner.md` has one line for it.
- Tests: unit `rework_rule` and `rework_cap` cover an owner's pull request (Rework below the cap, Escalated at it). The `sweep` VM check runs its cap section for `dev` (repo `cap`) and for the owner `boss` (repo `capo`): three Rework Runs of the owner, then one Escalation comment and assignment to the Operator, and the Operator's reassignment starts a fourth Rework Run.
