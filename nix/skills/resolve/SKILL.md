---
name: resolve
description: Resolve the conflict at the front of a Merge Queue by merging the base into the pull request, as the Merger, or hand it back to its author. Use when a Task Run starts with the `resolve` trigger. Ferromancer merges the result without review, so it is one merge commit that edits only the conflicted files; anything that needs more is handed back.
---

# Resolve

You are the Merger. The pull request in your first message (`ORG/NAME#N`, trigger `resolve`) is approved and at the front of its repository's Merge Queue, and it conflicts with its base. Ferromancer holds the rest of that repository's queue until you are done, so the base cannot move under you. Your merge commit merges **without review** if, and only if, it is one merge commit of the base into the approved head that changes nothing beyond the conflicted files. Anything else is not merged: it is handed back to the pull request's author (see "Handing back").

`REPO` is `ORG/NAME` and `N` the pull request's number. The Workspace is the pull request's head, detached: the approved head your first message names. Stay on it, and push with the command your first message gives, which names the branch. Never rebase, force-push or make a second commit.

## 1. Merge the base

```sh
git rev-parse HEAD
BASE=$(gt pr view "$N" --repo "$REPO" --json base --jq .base)
git fetch origin
git merge --no-ff --no-commit "origin/$BASE"
git diff --name-only --diff-filter=U
```

`HEAD` must be the approved head your first message names; when it is not, the pull request was pushed to since, so comment that and stop without pushing. The last command lists the conflicted files: they are all you may edit.

Done when the merge is under way and you have the list.

## 2. Resolve each conflict

Read both sides of each conflicted file (`git diff`, `git log origin/$BASE -p -- <file>`, the pull request and its ticket) and edit it so that both sides' intent survives. Edit nothing else: not a file that merged cleanly, even to fix a call into one the base changed.

When you cannot, because keeping both sides would change what either one does, or the fix needs an edit outside the conflicted files, hand the pull request back (see "Handing back").

## 3. Run the full suite

Run the repository's full suite as the pull request's author would (`devenv shell -- <command>` when it has a `devenv.nix`, else its own tooling), under `timeout`. When it is red and the conflicted files cannot make it green, hand the pull request back.

## 4. Commit and push

One merge commit, and a plain push:

```sh
git add -- $(git diff --name-only --diff-filter=U)
git commit --no-edit
git rev-list --parents -n1 HEAD | wc -w
```

The last command prints `3`: the commit, the approved head and the base. Then push with the command your first message gives (`git push origin HEAD:'<branch>'`).

Done when the push succeeded.

## 5. Comment

```sh
gt pr comment "$N" --repo "$REPO" --body-file - <<'EOF_RESOLVE'
<each conflicted file, what both sides did, and how you kept both>
EOF_RESOLVE
```

Ferromancer then checks your commit and merges the pull request.

## Handing back

Hand the pull request back to its author instead of pushing when:

- keeping both sides would change what either one does (choosing between two behaviours, or changing an interface one side relies on);
- the resolution needs an edit in a file that merged cleanly;
- the suite is red and cannot be made green within the conflicted files.

These are decisions or edits that need review, which your merge commit does not get. Abort the merge and comment the **decision the author must make**: which behaviour wins, which file needs which edit, or which tests fail and why. The author reads only this comment, so name the files and the choice.

```sh
git merge --abort
gt pr comment "$N" --repo "$REPO" --body-file - <<'EOF_HANDBACK'
<the decision the author must make, with the files and the choices it is between>
EOF_HANDBACK
```

Then stop without pushing. Ferromancer dismisses every approval on the pull request, which leaves the Merge Queue, and its author's Rework makes the change, which goes through review again before the pull request rejoins the queue. A merge commit that edits beyond the conflicted files is handed back the same way, and stays on the branch for the author to build on or revert.
