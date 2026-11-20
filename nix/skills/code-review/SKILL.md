---
name: code-review
description: Review a pull request against the repository's standards and the ticket it closes, end with a formal Gitea review (approve or request changes), and merge when your approval completes the requirement. Use when a pull request requests your review in a Task Run, or the Operator asks you to review one in a Chat Run.
---

# Code review

Review one pull request on two axes, **Standards** (does the code follow this repository's documented standards?) and **Spec** (does it do what the ticket asked?). A change can pass one and fail the other, so judge each on its own and never let one hide the other. End with one formal review, approve or request changes, never a plain comment.

`REPO` is `ORG/NAME` and `N` the pull request's number: in a Task Run your first message names them (`ORG/NAME#N`) and says whether more reviewers follow you, in a Chat Run the Operator does. Your token cannot list organisations, so take them from there. Your login is `git config user.name`.

A Task Run's Workspace is the pull request's head, detached. In a Chat Run, get it:

```sh
git clone "$(gt repo view "$REPO" --json clone_url --jq .clone_url)" && cd "${REPO#*/}"
git fetch -q origin -- "refs/pull/$N/head" && git checkout -q FETCH_HEAD
```

## 1. Read the pull request and its ticket

The description, comments and earlier reviews come first. When others reviewed before you, check that every point they raised is settled. The ticket is the issue the description closes (`Closes #n`); its acceptance criteria are the spec.

```sh
gt pr view "$N" --repo "$REPO" --comments
TICKET=$(gt pr view "$N" --repo "$REPO" --json body --jq .body | sed -n 's/^[Cc]loses #\([0-9][0-9]*\).*/\1/p' | head -1)
echo "ticket #$TICKET"
gt issue view "$TICKET" --repo "$REPO" --comments
```

An empty `TICKET` means no ticket: judge the description instead and say so in the review. Then read the diff:

```sh
gt pr diff "$N" --repo "$REPO"
```

Done when you can name each acceptance criterion and the files that answer it.

## 2. Review

The standards are every file that documents how code is written here: `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `CODING_STANDARDS.md`, `GLOSSARY.md`, `docs/adr/`, and the lint and format configuration. Run the repository's own checks (tests, lint, typecheck) in its environment, `devenv shell -- <command>` when it has a `devenv.nix`; a failing check is a finding.

**Standards pass.** Report every place the diff breaks a documented standard, citing the standard and `file:line`. Then the **smell baseline**, which applies even when a repository documents nothing: always a judgement call ("possible Feature Envy"), never a hard violation, overridden by any documented standard that endorses the pattern, and skipped when tooling already enforces it.

- **Mysterious Name**: a name that does not reveal what it does or holds. Rename; no honest name means a murky design.
- **Duplicated Code**: one logic shape in several hunks. Extract and call it from each.
- **Feature Envy**: a method that reaches into another object's data more than its own. Move it to the data.
- **Data Clumps**: the same few fields travelling together. Bundle them into a type.
- **Primitive Obsession**: a primitive standing in for a domain concept. Give it a small type.
- **Repeated Switches**: the same cascade on one type at several sites. Replace with polymorphism or one shared map.
- **Shotgun Surgery**: one logical change scattered over many files. Gather what changes together.
- **Divergent Change**: one module edited for several unrelated reasons. Split it.
- **Speculative Generality**: abstraction or hooks for needs the ticket lacks. Delete until a need shows.
- **Message Chains**: long `a.b().c().d()` navigation. Hide the walk behind one method.
- **Middle Man**: a function that only delegates. Call the target directly.

**Spec pass.** For each acceptance criterion say met, partial or missing, with the test or code that shows it. Add behaviour the ticket did not ask for (scope creep), and anything that looks implemented but is wrong. Quote the criterion for each finding.

Done when every acceptance criterion and every documented standard that touches the diff has a verdict.

## 3. Small fixes (optional)

Push a fix yourself only when it is small, certain and inside what the ticket asked: a typo, a missing import, a formatting slip. Anything else you ask the author for. Commit it in the repository's message style, then push to the pull request's own branch (a pull request from a fork or by AGit has no branch of this repository: ask for the change instead):

```sh
BRANCH=$(gt pr view "$N" --repo "$REPO" --json head --jq .head)
git push origin "HEAD:refs/heads/$BRANCH"
```

Your review lists each commit you pushed and why. An approval of earlier reviewers stays when you push, so say what changed under it.

## 4. Submit the review

Request changes for a documented standard broken, an acceptance criterion missing or wrong, a red check, or conflicts with the base branch; smells alone never block. Every requested change is specific and actionable (`file:line`, what is wrong, what to do), because the author reworks from your review alone. Otherwise approve. The body has the two passes under their headings and the fixes you pushed.

```sh
gt pr review "$N" --repo "$REPO" --approve --body-file - <<'EOF_APPROVE'
## Standards
<findings, or "no findings">

## Spec
<each acceptance criterion: met, with what shows it>

## Fixes I pushed
<each commit and why, or "none">
EOF_APPROVE
```

To ask for changes, run `gt pr review "$N" --repo "$REPO" --request-changes --body-file -` with the same body, its Standards and Spec holding what must change.

In a Chat Run, show the Operator the findings and your verdict first, and submit only after a yes (`ask_operator`, kind `confirm`).

Done when the review is submitted. A request for changes ends your Run.

## 5. Merge, when your approval completes the review

Merge only as the last reviewer. Two things say who that is: your first message (no reviewer follows you) and the ticket's `## Reviewers` list (your login is the last). A pull request without a ticket has only the message. Both must say last, because Gitea refuses an early merge anyway. When they say others follow you, stop after approving. When they disagree, the pull request is malformed: Escalate (comment, then `gt pr edit "$N" --repo "$REPO" --set-assignees "$OPERATOR"`, the account your prompt names).

```sh
LAST=$(gt issue view "$TICKET" --repo "$REPO" --json body --jq .body | sed -n '/^## Reviewers/,/^## /{/^## /!p}' | sed -n 's/^[0-9][0-9]*\. *\([^ ]*\).*/\1/p' | tail -1)
[ "$LAST" = "$(git config user.name)" ] && echo last || echo "not last: $LAST"
```

In a Chat Run, ask before merging (`ask_operator`, kind `confirm`). `--yes` answers gt's confirmation, which no terminal can. Merge the commit you reviewed, so a push after your review is not merged unseen. Gitea answers 405 "Please try again later" while it re-checks mergeability after a push or a rule change, so retry on that message alone, a few times:

```sh
for TRY in 1 2 3 4 5; do
  if OUT=$(gt pr merge "$N" --repo "$REPO" --yes --match-head-commit "$(git rev-parse HEAD)" 2>&1); then echo merged; break; fi
  case $OUT in
    *"official review requests"*) echo "others still review"; break ;;
    *"retry in a moment"*) echo "Gitea is re-checking: try $TRY"; sleep 5 ;;
    *) echo "$OUT"; break ;;
  esac
done
```

- `merged`: done.
- `others still review`: a reviewer still has to review, so the merge is theirs. Stop; your approval stands.
- `Gitea is re-checking` after every try: read `gt pr view "$N" --repo "$REPO" --json mergeable --jq .mergeable`. `false` means the branch conflicts with its base: request changes as in step 4 and say so. Otherwise Escalate.
- Any other message, such as a head that moved since your review (exit code 6): read it. A moved head means new commits to review, so go back to step 1; anything else you Escalate.
