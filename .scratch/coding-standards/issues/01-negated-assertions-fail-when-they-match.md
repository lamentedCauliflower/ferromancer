# 01: Negated assertions in the bundle check fail when they match

**What to build:** The `pi-bundle` check holds seven assertions written as `! grep ...`: no `@operator@` placeholder left in a bundle, no Avoid term of the glossary in the prompts, no GitHub tooling in the skills, no `gt pr merge` and no push in the reviewer's skill and prompt. None of them can fail. The check's script runs under `set -e`, and bash ignores a command whose status is negated with `!`, so a match is silently passed over. Today one of them matches: the skills scan finds `github` in the `implement` skill, whose `devenv inputs add` lines name flake inputs as `github:<owner>/<repo>`. Found writing the `coding-standards` skill.

Make each assertion fail the check when its pattern matches. Narrow the skills scan so a flake reference in `github:<owner>/<repo>` form passes, since devenv inputs are written that way (devenv's own error messages print them). Any other mention of GitHub, `gh`, local trackers or Claude Code tooling still fails.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] Each of the seven assertions fails `pi-bundle` when its pattern matches. Shown by planting one match per assertion, building, seeing the failure, and reverting. Record each in the Notes.
- [x] The skills scan accepts `github:<owner>/<repo>` flake references and still rejects `gh`, other mentions of GitHub, `.scratch`, Linear, sub-agents, "skill tool", "slash command" and `AskUserQuestion`.
- [x] Every assertion passes on the current sources. Any real match found besides the flake references in `implement` is fixed at its source, and named in the Notes.
- [x] The repository's other checks are searched for the same construct: a `!`-negated command that is not the last of its script, in a script run under `set -e`. Each one found is fixed the same way, or listed in the Notes with the reason it is left.
- [x] `pi-bundle`, `assertions` and `agent-assertions` pass.

## Notes

All boxes ticked. The fix is in `flake.nix`'s `pi-bundle` check only: each `! grep ...` became `grep ... && exit 1`. The `&&` list is exempt from `set -e` when grep finds nothing, and `exit 1` fails the build when it matches. The two `-q` ones lost `-q`, so a match is printed.

- **Each of the seven fails when it matches** (box 1). For each I planted a match, ran `nix build .#checks.x86_64-linux.pi-bundle`, saw `builder failed with exit code 1` with the matching lines printed above it, and restored the file. The reviewer-bundle and `gt pr merge`/push assertions cannot be planted in a source without an earlier assertion catching it first, so for lines 383, 385, 386, 401, 403, 406 and 408 I swapped the pattern for text the bundle holds (`Agent`, `Gitea`, `gt pr review`, ...) instead. Results, all "failed":
  - `@(operator|org)@` placeholder: pattern swapped to `Agent`. **It first did not fail even so**: `grep -r` skips the symlinks the bundle's files are, so this assertion could not match at all. Changed to `grep -RE`, as the reviewer scan already did, and then it failed.
  - Avoid terms, `chat`/`memory`, skills scan, reviewer GitHub scan, `gt pr merge`, push: each made to match `Gitea` (or `review` for `gh`, `gt pr review` for the merge one): failed.
- **Skills scan** (box 2): `grep -rniP '\bgh\b|github(?!:[\w.-]+/[\w.-]+)|...'`. Planted one line at a time in `nix/skills/implement/SKILL.md`, each failed the build: `gh pr list`, `see github.com`, bare `github`, `.scratch/x`, `Linear`, `subagents`, `sub-agent`, `skill tool`, `slash command`, `AskUserQuestion`. A line with `github:foo/bar and github:a-b/c.d` passed (build succeeded).
- **Current sources** (box 3): all seven pass; the only match of the old skills scan was the two `github:cachix/...` and `github:oxalica/...` flake references in `implement`, now accepted. No other real match, so no source changed.
- **Other checks** (box 4): searched every tracked `.nix`, `.sh`, `.py`, `.yml` and `.toml` file for a `!`-negated command. Besides the seven, there are three, all left: `nix/bundle.nix:28` (`! [ -e ... ] || jq ... || { ...; exit 1; }`, a `||` chain whose failure branch exits explicitly, so it works), `nix/e2e-host.sh:30` and `nix/guest.nix:668` (both an `if` condition, where `!` is the test). `[ ! ... ]` is not the construct. `grep -r` skipping symlinks was not looked for elsewhere (only the one assertion above was affected).
- **Checks** (box 5): `nix build .#checks.x86_64-linux.pi-bundle`, `.assertions` and `.agent-assertions` each built and printed their output path; `pi-bundle --rebuild` ran again and passed.
