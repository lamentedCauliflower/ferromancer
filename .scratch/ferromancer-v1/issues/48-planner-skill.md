# 48: Planner skill

**What to build:** Ferromancer's to-tickets skill for planners. It posts the plan as a comment, files vertical-slice tickets with native blocked-by links and a single implementer assignee each, names each ticket's required reviewers, and makes the PRD blocked by every ticket while keeping it assigned to the planner. It also covers the verify-and-close step when the PRD unblocks.

**Blocked by:** 17 (Package skills and extensions)

**Status:** done

- [x] Tickets use Gitea's native dependencies, not text-only 'Blocked by' lines
- [x] Each ticket is assigned to exactly one implementer, and assignment replaces rather than adds
- [x] The PRD ends up blocked by all its tickets
- [x] The skill covers the verify-and-close or follow-up-tickets step when the PRD unblocks

## Notes

- Skill: `nix/skills/to-tickets/SKILL.md`, adapted from `~/.claude/skills/to-tickets`, the planner's default through `roleSkills` in `nix/bundle.nix`. It has no triage label, no setup command and no local-file branch. Non-owner tokens lack `read:organization` (`src/provision.rs`: planner `write:issue`, `read:repository`, `read:user`), so `gt org list` fails for a planner (the flow check caught it): the skill takes `REPO` (`ORG/NAME`) from the Run's first message (`ORG/NAME#PRD`) or the Operator, and the Config Mirror is `${REPO%/*}/config`. Steps: tell a new PRD from a returned one (`gt issue view ... --json blocked_by --jq '.blocked_by | length'`), explore, slice (vertical, wide refactors as expand-contract), choose implementers and reviewers from the Config Mirror, post the plan comment, file the tickets, set blockers, assign, check. A Chat Run shows the breakdown and confirms it with `ask_operator`; a Task Run states its assumptions in the plan and Escalates when no implementer fits.
- Dependencies: gt 2.0.0 has them natively, so no `gt api`. `gt issue edit "$T" --add-blocked-by "$BLOCKERS"` for each ticket's blockers, then once for the PRD with every ticket (the PRD keeps its planner assignee). Tickets are created unassigned (`gt issue create ... --json number --jq .number`).
- Assignment: last, after every blocker, `gt issue edit "$T" --set-assignees "$IMPLEMENTER"` (replaces; `--add-assignee` would add). The check prints `.assignees | length` per ticket and the PRD's assignee logins and blocker numbers.
- Reviewers: the spec and tickets 24 and 79 do not say how a planner names them (only that the ticket does, and that Gitea needs every requested reviewer to review). The skill puts a `## Reviewers` section in each ticket body, a numbered list of reviewer logins in request order, the last of whom merges. Ticket 49's implement skill must read that section and pass the logins to `gt pr create --reviewer` in order.
- Verify-and-close: when the PRD returns (all blockers closed) the skill reads each ticket, checks the default branch against the PRD's user stories and Testing Decisions, then `gt issue close --comment`, or comments the gaps, files follow-up tickets (the PRD gains the new blockers, closed ones stay) and ends blocked again, or Escalates.
- Checks: `pi-bundle` (the planner's bundle holds exactly `to-tickets`; no `gh`/GitHub in any skill) and `skills-gt` (every command, flag and JSON field; a mutated copy with `--add-blocker` and `--set-assignee` fails it). `flow`: the fake planner runs the SKILL.md blocks as they stand (the state check, plan comment, `gt issue create` twice, `--add-blocked-by` for ticket 2 and the PRD, `--set-assignees`, the check; on the return Run the ticket listing and `gt issue close`), then asserts the blockers, one assignee each, the PRD still the planner's, and the same 7 Runs in the same order.
- `gt issue view --json assignees` prints login strings, and `blocked_by` entries are `{repository, number}` in no fixed order.
- Not run in the VM: Chat Run path, follow-up tickets, two reviewers per ticket, a planner Escalation.

### Real-model smoke

Pi 1.5.2, `deepseek/deepseek-flash`, `--tools read --no-session -p`, the planner's real bundle (base + planner prompt, to-tickets) in a temporary agent directory. Asked, in a Task Run, for the steps to plan a PRD with a billing page and a nightly job needing the billing model first, with two implementers and two reviewers in the Config Mirror. It read the skill and answered: check `blocked_by | length`, read the PRD, clone `config`, cut a data-model ticket and two blocked by it, comment the plan, create the tickets unassigned, `--add-blocked-by` for tickets then the PRD, `--set-assignees` last with one implementer each, name reviewers in order (the last merges), check, and on return verify then `gt issue close` or file follow-ups. Right.
