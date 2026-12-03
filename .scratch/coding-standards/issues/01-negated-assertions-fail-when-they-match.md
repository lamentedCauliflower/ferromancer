# 01: Negated assertions in the bundle check fail when they match

**What to build:** The `pi-bundle` check holds seven assertions written as `! grep ...`: no `@operator@` placeholder left in a bundle, no Avoid term of the glossary in the prompts, no GitHub tooling in the skills, no `gt pr merge` and no push in the reviewer's skill and prompt. None of them can fail. The check's script runs under `set -e`, and bash ignores a command whose status is negated with `!`, so a match is silently passed over. Today one of them matches: the skills scan finds `github` in the `implement` skill, whose `devenv inputs add` lines name flake inputs as `github:<owner>/<repo>`. Found writing the `coding-standards` skill.

Make each assertion fail the check when its pattern matches. Narrow the skills scan so a flake reference in `github:<owner>/<repo>` form passes, since devenv inputs are written that way (devenv's own error messages print them). Any other mention of GitHub, `gh`, local trackers or Claude Code tooling still fails.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Each of the seven assertions fails `pi-bundle` when its pattern matches. Shown by planting one match per assertion, building, seeing the failure, and reverting. Record each in the Notes.
- [ ] The skills scan accepts `github:<owner>/<repo>` flake references and still rejects `gh`, other mentions of GitHub, `.scratch`, Linear, sub-agents, "skill tool", "slash command" and `AskUserQuestion`.
- [ ] Every assertion passes on the current sources. Any real match found besides the flake references in `implement` is fixed at its source, and named in the Notes.
- [ ] The repository's other checks are searched for the same construct: a `!`-negated command that is not the last of its script, in a script run under `set -e`. Each one found is fixed the same way, or listed in the Notes with the reason it is left.
- [ ] `pi-bundle`, `assertions` and `agent-assertions` pass.
