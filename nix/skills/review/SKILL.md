---
name: review
description: Review a pull request through your lens skills (such as code-review) and against the ticket it closes, end with a formal Gitea review (approve or request changes), and merge when your approval completes the requirement. Use when a pull request requests your review in a Task Run, or the Operator asks you to review one in a Chat Run.
---

# Review

Review one pull request through your **lenses** (what you look for: code, docs, design, security) and the **Spec** (does it do what the ticket asked?). A change can pass one and fail another, so judge each on its own and never let one hide another. End with one formal review, approve or request changes, never a plain comment.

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

## 2. Judge it

Judge the diff through your **lenses**. A lens is a skill that says what a review looks for and what blocks: `code-review` for code (standards, smells and the repository's checks), or another skill the Operator gave you, for docs, design or security. Load every lens skill you have and do what each says. With none, the focus your description in the Config Mirror names is your lens (the `ferro` skill shows how to read it), so a reviewer need not review code.

Then the **Spec pass**, every reviewer's whatever the lens: for each acceptance criterion say met, partial or missing, with what shows it (a test, the code, the page). Add behaviour the ticket did not ask for (scope creep), and anything that looks done but is wrong. Quote the criterion for each finding.

Done when every acceptance criterion and every lens has a verdict.

## 3. Submit the review

Fixes are the author's, made by their Rework (your token cannot push): a typo or a small slip is a requested change like any other. Request changes for what a lens says blocks, an acceptance criterion missing or wrong, or conflicts with the base branch (the author merges the base into the branch, never rebases). Every requested change is specific and actionable (`file:line`, what is wrong, what to do), because the author reworks from your review alone. Otherwise approve. The body has a section per lens, under the heading the lens names, then the Spec pass.

```sh
gt pr review "$N" --repo "$REPO" --approve --body-file - <<'EOF_APPROVE'
## <each lens's heading, such as Standards>
<findings, or "no findings">

## Spec
<each acceptance criterion: met, with what shows it>
EOF_APPROVE
```

To ask for changes, run `gt pr review "$N" --repo "$REPO" --request-changes --body-file -` with the same body, its sections holding what must change.

In a Chat Run, show the Operator the findings and your verdict first, and submit only after a yes (`ask_operator`, kind `confirm`).

Done when the review is submitted. A request for changes ends your Run.

## 4. Merge, when your approval completes the review

Merge only as the last reviewer. Two things say who that is: your first message (no reviewer follows you) and the ticket's `## Reviewers` list (your login is the last). A pull request without a ticket has only the message. Both must say last, because Gitea refuses an early merge anyway. When they say others follow you, stop after approving. When they disagree, the pull request is malformed: Escalate (comment, then `gt pr edit "$N" --repo "$REPO" --set-assignees "$OPERATOR"`, the account your prompt names).

```sh
LAST=$(gt issue view "$TICKET" --repo "$REPO" --json body --jq .body | sed -n '/^## Reviewers/,/^## /{/^## /!p}' | sed -n 's/^[0-9][0-9]*\. *\([^ ]*\).*/\1/p' | tail -1)
[ "$LAST" = "$(git config user.name)" ] && echo last || echo "not last: $LAST"
```

In a Chat Run, ask before merging (`ask_operator`, kind `confirm`). `--yes` answers gt's confirmation, which no terminal can. Merge the commit you reviewed, so a push after your review (the author's Rework) is not merged unseen. Gitea answers 405 "Please try again later" while it re-checks mergeability after a push or a rule change, so retry on that message alone, a few times:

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
- `Gitea is re-checking` after every try: read `gt pr view "$N" --repo "$REPO" --json mergeable --jq .mergeable`. `false` means the branch conflicts with its base: request changes as in step 3, say so and ask the author to merge the base. Otherwise Escalate.
- Any other message, such as a head that moved since your review (exit code 6): read it. A moved head means new commits to review, so go back to step 1; anything else you Escalate.
