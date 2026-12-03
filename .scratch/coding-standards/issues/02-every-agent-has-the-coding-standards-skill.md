# 02: Every Agent has the `coding-standards` skill

**What to build:** The `coding-standards` skill is built in, with a page per language of preferred patterns and anti-patterns. v1 has `rust.md` and `devenv.md`. Today an Agent has it only when it declares it as a `builtin`. Every Agent writes, reworks or reviews code at some point, or files work for those who do. So the skill joins `ferro` in every Agent's bundle, whatever the Agent's Role, skills or exclusion options, and no option removes it. Follow the `ferro` skill's ticket (`docs/04`) for where each piece goes.

**Blocked by:** 01 (Negated assertions in the bundle check fail when they match), so the bundle's scan for GitHub tooling really covers the skill's pages.

**Status:** ready-for-agent

- [ ] The skill is in every Agent's bundle, whatever its Role, skills or exclusion options. An eval assertion shows it for each Role, with every exclusion option used up.
- [ ] Each bundle holds all the skill's pages beside its `SKILL.md`: `rust.md`, `devenv.md` and any later page. A build assertion fails when a page is missing.
- [ ] No option adds or removes it: `coding-standards` leaves the list of valid `builtin` names, as `ferro` does. An Agent that declared it since v1 either gets one copy, or fails evaluation with a message saying every Agent has it. Say which in the Notes, and why.
- [ ] The Config Mirror's `Skills:` line lists it for every Agent.
- [ ] The boot check's listing of a Run's skills shows `coding-standards`, and its `SKILL.md` and pages are readable from the Workspace.
- [ ] The Agents guide's Skills section says every Agent has it, beside `ferro`, and what it is for. The `skills` option description says the same, and the options reference is regenerated.
- [ ] `pi-bundle`, `assertions`, `agent-assertions`, `options-doc`, `skills-gt` and `pi-packages` pass, and so do the `runs` and `boot` VM checks.
