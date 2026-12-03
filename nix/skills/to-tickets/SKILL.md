---
name: to-tickets
description: Break a PRD into vertical-slice tickets with native blockers, one implementer each and named reviewers, then block the PRD on them; when the PRD returns with every ticket closed, verify it and close it or file follow-up tickets. Use when a PRD issue is assigned to you in a Task Run, or the Operator asks you to plan one in a Chat Run.
---

# To tickets

Turn a PRD into **tickets**: vertical slices, each blocked by the tickets that gate it. Gitea's native blockers carry every dependency, never text.

`REPO` is the PRD's repository as `ORG/NAME` and `PRD` its issue number: in a Task Run your first message names them (`ORG/NAME#PRD`), in a Chat Run the Operator does. Your token cannot list organisations, so take them from there.

Two cases, told apart by the PRD's blockers:

```sh
gt issue view "$PRD" --repo "$REPO" --json blocked_by --jq '.blocked_by | length'
```

`0` is a new PRD: do steps 1 to 6. Anything else means you filed tickets and they are all closed: go to "When the PRD returns".

## 1. Explore

A Task Run's Workspace already holds the repository; in a Chat Run clone it first (`git clone $(gt repo view $REPO --json clone_url --jq .clone_url)`). Read the PRD with its comments (`gt issue view "$PRD" --repo "$REPO" --comments`), `GLOSSARY.md`, `docs/adr/` and the code the PRD touches. Write tickets in the glossary's words and respect the ADRs. Your access to code is read-only: write none.

## 2. Slice

Cut the PRD into **tracer bullets**: each ticket is a narrow but complete path through every layer (schema, API, UI, tests), demoable or verifiable alone, and small enough for one fresh Run of an implementer. Do any prefactoring first.

A **wide refactor** (one mechanical change whose blast radius spans the codebase, so no vertical slice lands green) goes as expand-contract: a ticket adds the new form beside the old, tickets blocked by it migrate callers in batches, and a last ticket blocked by every batch deletes the old form.

Give each ticket its blockers: the tickets that must close before it can start. Block only on a real dependency (it needs that ticket's code or decision). Independent tickets run in parallel, so prefer slices that don't depend on each other.

## 3. Choose implementers and reviewers

Clone the Config Mirror (`git clone $(gt repo view ${REPO%/*}/config --json clone_url --jq .clone_url) ~/config`) and read each Agent's Role and description.

- **Implementer:** exactly one per ticket, the implementer whose description best fits it.
- **Reviewers:** the reviewers whose pull request review the ticket requires, in order, each a reviewer-Role Agent whose description fits. Name one unless the ticket needs more (a security-sensitive change may need a second). They review in this order, and every one of them must approve before Ferromancer merges the pull request.

Nobody fits: ask the Operator in a Chat Run, Escalate in a Task Run (comment what is missing, then `gt issue edit "$PRD" --repo "$REPO" --set-assignees "$OPERATOR"`, the account your prompt names) and stop before filing anything.

## 4. Post the plan

In a Chat Run, show the breakdown in chat first: for each ticket its title, blockers, what it delivers, implementer and reviewers. Ask about granularity and blockers (`ask_operator`, kind `confirm` for the whole breakdown), and file only after a yes. In a Task Run nobody answers: state your assumptions in the plan.

Comment the plan on the PRD. It names every ticket by title with its blockers, implementer and reviewers.

```sh
gt issue comment "$PRD" --repo "$REPO" --body-file - <<'EOF_PLAN'
<the plan>
EOF_PLAN
```

## 5. File the tickets

Create them in dependency order, unassigned, and note each new number (`T`). Assigning starts the work, so assignment waits for step 6.

```sh
gt issue create --repo "$REPO" --title "$TITLE" --body-file - --no-input --json number --jq .number <<'EOF_TICKET'
<the ticket, from the template below>
EOF_TICKET
```

Then set the blockers. Run this once for each ticket with blockers (`T` the ticket, `BLOCKERS` comma-separated numbers), then once for the PRD with every ticket as its blockers. Leave the PRD assigned to you: Ferro starts you on it again when its last blocker closes.

```sh
gt issue edit "$T" --repo "$REPO" --add-blocked-by "$BLOCKERS"
```

## 6. Assign and check

Assign last, once all the blockers are set, one implementer per ticket (`--set-assignees` replaces any assignee, where `--add-assignee` would add a second):

```sh
gt issue edit "$T" --repo "$REPO" --set-assignees "$IMPLEMENTER"
```

Check every ticket prints `1`, and the PRD lists every ticket and only you as assignee:

```sh
gt issue view "$T" --repo "$REPO" --json assignees --jq '.assignees | length'
gt issue view "$PRD" --repo "$REPO" --json assignees,blocked_by --jq '[.assignees, (.blocked_by | map(.number))]'
```

The PRD is now blocked, so your Run ends with it changed. Give the Operator the ticket links in a Chat Run.

## When the PRD returns

Every ticket is closed, so you may close the PRD only if the work delivers it. List the tickets and read each one's outcome:

```sh
for T in $(gt issue view "$PRD" --repo "$REPO" --json blocked_by --jq '.blocked_by[].number'); do gt issue view "$T" --repo "$REPO" --comments; done
```

Check the merged code (the repository's default branch, in your Workspace) against the PRD: every user story, and the Testing Decisions. Run its tests when you can.

- **Complete:** close the PRD with a comment saying what you verified.

```sh
gt issue close "$PRD" --repo "$REPO" --comment "Verified against the PRD: <what you checked>"
```

- **Gaps:** comment each gap on the PRD, file follow-up tickets for them with steps 2 to 6 (in step 5, the PRD's blockers gain the new tickets and its closed ones stay), and end blocked again.
- **A decision only the Operator can make:** Escalate, as in step 3.

## Ticket template

```md
## Parent

Part of #<PRD>

## What to build

The end-to-end behaviour this ticket makes work, from the user's perspective, not a layer-by-layer list. Name no file paths or code, which go stale; the exception is a snippet from a prototype that states a decision more exactly than prose, trimmed to the decision.

## Acceptance criteria

- [ ] Criterion 1
- [ ] Criterion 2

## Reviewers

1. <first reviewer's login>
2. <next reviewer's login, if any>
```

`Reviewers` is the order the pull request requests them, which is the order they review in. Blockers are native, so the body holds none.
