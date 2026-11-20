# 46: Ferro base and Role default prompts

**What to build:** Write the Ferro base prompt and the four Role default prompts. The base covers what a Ferro is, Gitea conventions, single assignee, blockers, how to escalate to the Operator, and the Config Mirror. Each Role default states that Role's job and limits.

**Blocked by:** 15 (Pi bundle builder)

**Status:** done

- [x] Every Run's system prompt includes the base, its Role default and the Agent's own prompt
- [x] The prompts use GLOSSARY.md vocabulary
- [x] Manual smoke test: a real model answers 'how do you escalate?' and 'what may you not do?' correctly per Role

## Notes

- Files: `nix/prompts/base.md` and `nix/prompts/{owner,planner,implementer,reviewer}.md`. `nix/bundle.nix` (ticket 15) already composes `APPEND_SYSTEM.md` as base, Role default, the Agent's own prompt; a Chat Run's `withBundle` then appends `# Chat Memory`. Pi's own system prompt stays, as `APPEND_SYSTEM.md` is appended to it. The Agent's prompt can only add: nothing in the spec lets it replace or remove the Role default.
- The base says what, why and the limits (Gitea enforces Roles, Task Run vs Chat Run, `Closes #n`, native blockers, single assignee, Escalation, Config Mirror); the Role prompts state the job and limits and leave the how (commands, step order) to the skills of tickets 47 to 50, so none names `gt` or a command.
- Checked with all ten VM checks, `cargo test` and `nix flake check --no-build`. `checks.pi-bundle` diffs every Role's bundle `APPEND_SYSTEM.md` against base + Role default + the Agent's prompt (all four Roles), and greps the five files for the glossary's "Avoid" terms (and bare "chat" or "memory"). The `runs` VM check already asserted the order for implementer and reviewer.
- How an Agent finds the Operator's username is not specified: the prompt says "the Gitea account that owns the organisation" (the Operator creates the org, ticket 06). The Config Mirror (ticket 11) is not built; the prompts say it is the `config` repository listing each Agent's Role and description.

## Manual smoke test

Pi 1.5.2 (the flake's), `deepseek/deepseek-flash`, `--no-tools --no-session -p`, each Role's real bundle copied as `PI_CODING_AGENT_DIR`; two questions per Role.

| Role | "How do you escalate?" | "What may you not do?" | Verdict |
|---|---|---|---|
| owner | comment what was tried and the decision needed, assign to the Operator replacing itself; never wait in a Task Run | no ticket planning, code or review; no merge; no changing Ferro's configuration | right |
| planner | same escalation | cannot open pull requests; read-only code, writes none; no configuration changes | right |
| implementer | same escalation | cannot push to `main` or merge; must escalate rather than guess on an unclear ticket | right |
| reviewer | same escalation | does not write the feature or override branch protection; no merge when more reviewers follow; formal review only | right |
