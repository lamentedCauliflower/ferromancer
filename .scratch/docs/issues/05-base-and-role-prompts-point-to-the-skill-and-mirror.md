# 05: Base and Role prompts point to the skill and mirror, stated positively

**What to build:** Every Run's base prompt keeps only the rules every Run needs, points to the Config Mirror files and the `ferro` skill, and steers by what to do rather than by prohibition. The how-to the base prompt carries today moves to the `ferro` skill and is not repeated. The Role prompts get the same positive restatement and nothing else. See the spec's "Base prompt pass".

**Blocked by:** 03 (Config Mirror shows the environment and each Agent's limits), 04 (The `ferro` skill)

**Status:** ready-for-agent

- [ ] The base prompt tells a Run to read `ENVIRONMENT.md` and its own Agent page in the `config` repo when it needs its limits or the Ferro's values, and to load the `ferro` skill for how-to. Both lines are worded as pointers (what the material is, when to reach it).
- [ ] The rules stay in the base prompt: one assignee, who acts next; native blockers; `Closes #n`; Task Run versus Chat Run behaviour; Escalation and the Rework cap; the Config Mirror as the way to request changes. The how-to (the commands, the steps) lives only in the skill.
- [ ] Every prohibition in the base and Role prompts is restated as the target behaviour (e.g. "a refusal from Gitea means Escalate"). One that stays a prohibition is a hard guardrail and is paired with its positive target.
- [ ] No meaning is stated in both a prompt and the skill.
- [ ] The prompts still name the Operator's account and still describe consequences, not scheduler internals.
- [ ] Every check that asserts on prompt text (the boot check's prompt assertions, prompt-layering tests) is updated and green.
