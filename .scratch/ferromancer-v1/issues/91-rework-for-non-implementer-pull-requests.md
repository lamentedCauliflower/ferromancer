# 91: Rework for non-implementer pull requests

**What to build:** Ticket 47's domain-modeling skill has the owner commit glossary and ADR changes on a `docs/<slug>` branch with a pull request, because `main` takes no direct pushes. But Rework is defined as "a Task Run of the Implementer on its own pull request" (`GLOSSARY.md`), so if a Reviewer requests changes on the owner's pull request, nothing ever runs: it stalls silently. Found reviewing ticket 47.

**Decision (Operator, 2026-11-20): (a).** Rework applies to whichever Agent opened the pull request, of any Role. Options considered:
- (a) Rework applies to whichever Agent opened the pull request, of any Role (recommended: smallest change; the cap and Escalation from ticket 26 then cover it too);
- (b) owners don't open pull requests: docs changes go into the PRD and an implementer's ticket carries them;
- (c) docs pull requests are exempt from review (a protection rule for `docs/**`), which weakens "Gitea enforces Roles".

**Blocked by:** 47 (Owner skills)

**Status:** ready-for-agent

- [ ] The decision is recorded in `GLOSSARY.md` (Rework) and the spec
- [ ] A VM test: a request-changes review on an owner's pull request leads to a Rework Run of that owner, and the Rework cap (ticket 26) Escalates it like an implementer's
- [ ] The owner skills and prompts match the decision
