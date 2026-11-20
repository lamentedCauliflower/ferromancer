# 47: Owner skills

**What to build:** Ferromancer's owner skills are grill-with-docs, to-spec and domain-modeling, adapted from Pocock's for Gitea and the `gt` CLI. to-spec files the PRD as an issue assigned to the planner whose description best fits, splitting across planners when the PRD spans domains. These are the owner Role's defaults.

**Blocked by:** 17 (Package skills and extensions)

**Status:** done

- [x] Skills reference `gt` and Gitea, never `gh` or GitHub
- [x] to-spec creates the repo when needed, files the PRD issue and assigns exactly one planner, chosen from the Config Mirror descriptions
- [x] These are the default skills for owner Agents

## Notes

- Skills: `nix/skills/{grill-with-docs,to-spec,domain-modeling}`, adapted from `~/.claude/skills`. Changes from the sources:
  - **grill-with-docs** inlines the `grilling` skill it called (Pi has no skill-call tool and no sub-agents, so facts are looked up with `bash` and `read`). A Chat Run asks rounds in plain chat, or one decision at a time with `ask_operator`, and acts only after a `confirm`. In a Task Run it asks nothing: it works from the issue's text and Escalates (comment, `gt issue edit --set-assignees` to the Operator) when only the Operator can decide.
  - **to-spec** runs in either kind of Run. It no longer asks the Operator to run a setup command or applies a triage label (Ferro's trigger is the assignment). Steps: explore, seams, choose the planners from the `config` repository's Agent list, create the repository (`gt repo view ... || gt repo create ...`), file each PRD with exactly one `--assignee`, check the count, and close the idea issue. The PRD template is the source's.
  - **domain-modeling** keeps the source's discipline and its two format files. Docs are committed on a `docs/<slug>` branch with a pull request requesting a reviewer, because `main` takes no direct pushes (spec, Repo protector).
- Default wiring: `roleSkills` in `nix/bundle.nix` puts the owner's three built-in skills ahead of the Agent's own `skills`. The other Roles have none yet (tickets 48 to 50 fill theirs). `ferro-placeholder` was never a default, so it stays only for tests.
- Checks:
  - `pi-bundle`: the owner's bundle holds exactly the three skills, the planner's none, and no skill file mentions `gh`, GitHub, `.scratch`, Linear, sub-agents, a skill tool or slash commands.
  - `skills-gt` (`nix/tests/skills-gt.py`): every `gt` command line in the skills names a real subcommand of the pinned gt 2.0.0, and each flag and `--json` field is in that command's `--help`. A mutated copy (a wrong flag, subcommand and field) fails it.
  - `flow` VM check: the owner's fake Pi runs the to-spec blocks as they stand in `SKILL.md` (extracted, not retyped): `ORG=$(gt org list ...)`, `gt repo create` (twice: the second finds the repository and creates nothing), `gt issue create --assignee plan ... --json number,url` and the assignee count (`1`).
- `gt` commands used, all verified against `gt --help` of the built package: `org list`, `repo view`, `repo create`, `issue create`, `issue view`, `issue edit`, `issue close`, `pr create`, and the flags in the skills. Run in the VM: `org list`, `repo view`, `repo create`, `issue create`, `issue view`. Not run: `issue edit`, `issue close`, `pr create` (help only).
- Gap for tickets 48 to 50 (and 89): `gt repo clone` fails in a Run ("Gitea clone URL does not match the selected instance"), as Gitea's root URL is the proxied `http://localhost/gitea/` while `GITEA_CLI_HOST` is the Run's loopback. The skills use `git clone "$GITEA_CLI_HOST/ORG/NAME.git"`, which works with the Run's git credentials (flow check). Use it too, or `gt repo view`/`gt api` for reads.
- Not done: reading a real Config Mirror (ticket 11 is not built; the skill says to clone `config` and read each Agent's Role and description, as `base.md` does); an owner docs pull request has no Rework path (Rework is the Implementer's), so a requested change on it waits for the Operator; two planners in one PRD split was not run (the VM has one planner).

### Real-model smoke

Pi 1.5.2, `deepseek/deepseek-flash`, `--tools read --no-session -p`, the owner's skills and prompts (base + owner) in a temporary agent directory. Asked, in a Task Run, for the steps to file PRDs for a billing page and a nightly reports job that need different planners. It read `to-spec` and answered: find the organisation, read the idea issue, clone `config` and pick one planner per domain (or Escalate), create the repository when missing, clone and read the glossary and ADRs, state the seams under Testing Decisions (no `ask_operator` in a Task Run), file one self-contained PRD per planner with a single `--assignee` and the other PRD named under Further Notes, check each has one assignee, then close the idea with the links. Right.
