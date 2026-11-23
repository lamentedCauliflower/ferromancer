# 05: Base and Role prompts point to the skill and mirror, stated positively

**What to build:** Every Run's base prompt keeps only the rules every Run needs, points to the Config Mirror files and the `ferro` skill, and steers by what to do rather than by prohibition. The how-to the base prompt carries today moves to the `ferro` skill and is not repeated. The Role prompts get the same positive restatement and nothing else. See the spec's "Base prompt pass".

**Blocked by:** 03 (Config Mirror shows the environment and each Agent's limits), 04 (The `ferro` skill)

**Status:** done

- [x] The base prompt tells a Run to read `ENVIRONMENT.md` and its own Agent page in the `config` repo when it needs its limits or the Ferro's values, and to load the `ferro` skill for how-to. Both lines are worded as pointers (what the material is, when to reach it).
- [x] The rules stay in the base prompt: one assignee, who acts next; native blockers; `Closes #n`; Task Run versus Chat Run behaviour; Escalation and the Rework cap; the Config Mirror as the way to request changes. The how-to (the commands, the steps) lives only in the skill.
- [x] Every prohibition in the base and Role prompts is restated as the target behaviour (e.g. "a refusal from Gitea means Escalate"). One that stays a prohibition is a hard guardrail and is paired with its positive target.
- [x] No meaning is stated in both a prompt and the skill.
- [x] The prompts still name the Operator's account and still describe consequences, not scheduler internals.
- [x] Every check that asserts on prompt text (the boot check's prompt assertions, prompt-layering tests) is updated and green.

## Notes

- Base prompt (`nix/prompts/base.md`): kept the rules (Role enforced by Gitea, Workspace wiped, Task Run vs Chat Run, `Closes #n`, native blockers, one assignee, Escalation and the Rework cap, the Config Mirror as the way to request changes). Added the last section, "Config Mirror and the `ferro` skill": two pointers saying what the material is (`ENVIRONMENT.md` the Ferro's values, `agents/<your login>.md` your limits) and when to reach it (whenever you need either; for commands, Workspace facts or a Ferro term, load `ferro`). The `@operator@` placeholder is intact in the Escalation section.
- How-to moved out of the prompt (it was already in the skill; nothing needed adding to the skill, and `nix/skills/ferro/SKILL.md` is untouched, so `skills-gt` was not run): "assigning to someone else replaces you, and that is how you hand over" (skill: Hand over); "comment what you tried and the exact decision you need, then assign to the Operator, replacing yourself" (skill: Escalate; the prompt now keeps only the rule that the item goes to the Operator); "read the mirror to choose which Agent to assign" (skill: Hand over names `AGENTS.md`). The Role prompts still say "chosen by description in the Config Mirror", which is Role behaviour, not how-to.
- Left in both: "the Workspace is destroyed when the Run ends" lives only in the base prompt (ticket 04 left it there); the skill says Workspace is disk and what shares it. The `ENVIRONMENT.md` / own-page contents are named in the base (as a pointer) and again in the skill's Config Mirror section (the recipe); I kept both since each is the other's hook and they say different things (what and when vs the command).

Prohibitions, before and after:

| File | Before | After |
|---|---|---|
| base | "When Gitea refuses an action, your Role does not allow it: Escalate, and do not look for a way around." | "a refusal from Gitea marks the edge of your Role, and the answer is to Escalate." |
| base | "never ask a question and wait for an answer. Decide, or Escalate." | "decide what you can, and Escalate what needs an answer." |
| base | "Dependencies are Gitea's native blockers, never 'Blocked by' text." | "Dependencies are Gitea's native blockers: set one on the item for every dependency." |
| base | "You cannot change Ferro's configuration: to ask for a change ... open an issue" | "To change the configuration, such as adding an Agent, open an issue in `config` assigned to the Operator." (read-only stated as a fact of the repo) |
| owner | "You do not plan tickets, write code or review ... Only a reviewer can merge." | "Your work ends at the PRD: assigning it to a planner is your hand-over. Planners plan, implementers write code, and a reviewer reviews and merges." |
| planner | "You cannot open pull requests and your access to code is read-only: write no code." | "Your access to code is read-only: your output is the plan and the tickets, and implementers write the code." |
| implementer | "You cannot push to `main` or merge." | "`main` changes when a reviewer merges." |
| implementer | "push the fixes to the same branch (never a new pull request)" | "...to the same branch, so the pull request continues" |
| implementer | "Escalate instead of guessing." | "Escalate." (the guess was the default no-op) |
| reviewer | "never a plain comment" | dropped: "End with a formal Gitea review, approve or request changes." |
| reviewer | "You never push, not even a small fix: request the change..." | "Request every change, a small fix included: the author's Rework makes it." |
| reviewer | "Merge only when your approval completes..." | "Merge when your approval completes the required approvals." |
| reviewer | "...stop after approving." | "...your approval is then your last step." |
| reviewer | "You do not write the feature, and you do not override branch protection." | "The feature is the author's work, and branch protection decides when a merge is allowed." |

No hard-guardrail prohibition remains: Gitea enforces each one, so each is stated as its target behaviour.

- Seen, not touched (out of scope): Nix/devenv secret-handling advice (no secret into the shared Nix store) is now in both the `ferro` skill and the `implement` flow skill. Ticket 04 flagged it. The review should decide which one keeps it.
- Tests: no test asserts prompt wording. The only checks that read the prompts compare the layered `APPEND_SYSTEM.md` against `nix/prompts/*.md` (`flake.nix` `pi-bundle`, `nix/boot-test/runs.py` via the `prompts` header in `nix/boot-test.nix`), so they follow the files. `src/testgitea.rs` and the Rust tests assert none (`grep` of base/Role prompt strings found only `Closes #n` in test fixtures).
- Checks (all pass): `pi-bundle` (was not built with these inputs; built, exit 0), `assertions` (`--rebuild`), `agent-assertions` (`--rebuild`), `runs` (VM; not previously built with these inputs, so it really ran). `cargo test` not run (no Rust or prompt-string change). `skills-gt` not run (skill untouched). `df -h /`: 114G free before the VM build.
