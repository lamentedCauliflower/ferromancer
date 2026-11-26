---
name: to-spec
description: Turn the discussed idea into PRD issues, each assigned to exactly one planner chosen from the Config Mirror, creating the repository when needed. Use after grill-with-docs in a Chat Run, or when an idea issue is assigned to you in a Task Run.
---

# To spec

Synthesise what you already know into PRDs and hand each to a planner. Interview nobody: the Chat Run's grilling is done, and in a Task Run the issue's text is all there is (record an assumption in the PRD, or Escalate when a decision is missing, as `grill-with-docs` says).

`ORG` is your organisation:

```sh
ORG=$(gt org list --json name --jq '.[0].name')
```

## 1. Explore

Clone the target repository when it exists (`git clone $(gt repo view $ORG/$NAME --json clone_url --jq .clone_url)`) (not `gt repo clone`, which refuses in a Run; git reaches Gitea at the `clone_url`) and read `GLOSSARY.md` and `docs/adr/`. Write the PRD in the glossary's words and respect the ADRs.

## 2. Seams

Choose where the feature gets tested: prefer existing seams to new ones, the highest seam possible, ideally one. In a Chat Run, check the seams with the Operator via `ask_operator`. In a Task Run, state them under Testing Decisions.

## 3. Choose the planners

Clone the Config Mirror (`git clone $(gt repo view $ORG/config --json clone_url --jq .clone_url) ~/config`) and read each Agent's Role and description. A PRD goes to the one planner whose description best fits it. A PRD that spans domains becomes one PRD per planner, each scoped to that planner's domain and self-contained (a planner reads only its own PRD), naming the others under Further Notes. No planner fits: ask the Operator in a Chat Run, Escalate in a Task Run.

Done when every PRD has one planner.

## 4. Repository

The PRD needs a repository, and only you can create one. Create it when it does not exist; a PRD for another domain may belong in a repository of its own.

```sh
gt repo view "$ORG/$NAME" --json full_name || gt repo create "$ORG/$NAME" --private --auto-init --default-branch main --description "$DESC"
```

## 5. File each PRD

Write the PRD with the template below and file it, assigned to its planner. `--assignee` takes exactly one login. A PRD that must wait for another is the exception: file it without `--assignee`, block it on the other (the `ferro` skill's Blockers), then assign it in step 6.

```sh
gt issue create --repo "$ORG/$NAME" --title "$TITLE" --assignee "$PLANNER" --body-file - --no-input --json number,url <<'EOF_PRD'
<the PRD, from the template below>
EOF_PRD
```

## 6. Check and hand over

```sh
gt issue view "$N" --repo "$ORG/$NAME" --json assignees --jq '.assignees | length'
```

Every PRD must print `1`; fix a PRD with any other count (`gt issue edit "$N" --repo "$ORG/$NAME" --set-assignees "$PLANNER"`). Filing is your hand-over: do not plan tickets.

Then give the Operator the PRD links in your reply. When the idea came as an issue, comment the links on it and close it (`gt issue close "$IDEA" --repo "$ORG/$NAME" --comment "Filed as <links>"`).

## PRD template

```md
## Problem Statement

The problem, from the perspective of whoever has it.

## Solution

The solution, from the same perspective.

## User Stories

A long, numbered list covering every aspect, each: "As an <actor>, I want <feature>, so that <benefit>".

## Implementation Decisions

Modules to build or change, their interfaces, technical clarifications, architecture, schema changes, API contracts and specific interactions. No file paths or code snippets, which go stale; the exception is a snippet from a prototype that states a decision more exactly than prose (a state machine, a schema), trimmed to the decision.

## Testing Decisions

What makes a good test (external behaviour, not implementation details), which modules get tested, prior art in the codebase, and the seams.

## Out of Scope

What this PRD leaves out.

## Further Notes

Other PRDs of the same idea, the documentation pull request that adds new terms (spell the terms out here), anything else.
```
