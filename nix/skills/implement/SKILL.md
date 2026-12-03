---
name: implement
description: Turn a ticket into a pull request test-first, or rework your pull request after a reviewer requests changes or the Merger hands it back. Use when a ticket is assigned to you or your own pull request is returned to you in a Task Run, or when the Operator asks you to implement a ticket in a Chat Run.
---

# Implement

Your first message names the item as `ORG/NAME#N` and the trigger: `issue` is a ticket to build (steps 1 to 6), `rework` is your pull request that a reviewer sent back or the Merger handed back (go to "Rework"). In a Chat Run the Operator names the ticket. `REPO` is `ORG/NAME`.

The Workspace of a Task Run already holds the repository. In a Chat Run, clone it:

```sh
git clone "$(gt repo view "$REPO" --json clone_url --jq .clone_url)"
```

A ticket you cannot build as written, or whose `## Reviewers` section is missing, you Escalate: comment what is missing, then `gt issue edit "$N" --repo "$REPO" --set-assignees "$OPERATOR"` (the account your prompt names). In a Chat Run ask the Operator instead.

## 1. Read the ticket

```sh
gt issue view "$N" --repo "$REPO" --comments
```

Its acceptance criteria are the work. Read `GLOSSARY.md`, `docs/adr/` and the code the ticket touches.

Done when you can name the test each acceptance criterion needs.

## 2. Reviewers

The ticket's `## Reviewers` section is a numbered list of logins, in the order they review. Take them:

```sh
REVIEWERS=$(gt issue view "$N" --repo "$REPO" --json body --jq .body | sed -n '/^## Reviewers/,/^## /{/^## /!p}' | sed -n 's/^[0-9][0-9]*\. *\([^ ]*\).*/\1/p' | paste -sd, -)
echo "$REVIEWERS"
```

Done when it prints at least one login.

## 3. Environment

`devenv` and `nix` are on `PATH`, and what a Run builds or downloads is cached for the next Run. With a `devenv.nix` in the repository, run every command in its environment, `devenv shell -- <command>`.

Without one, use the repository's own tooling (its README, lockfile, scripts and CI configuration) with what is on `PATH`. Only when the project needs a toolchain that is not there, set up a devenv of your own for this Workspace, and keep it out of the pull request: run `devenv init`, undo what it did to `.gitignore` (`git checkout -- .gitignore`, or delete the file if it was not tracked), put `devenv.nix`, `devenv.yaml`, `devenv.lock`, `.devenv*` and `.envrc` in `.git/info/exclude` (never in a tracked file), and write the toolchain in `devenv.nix`. A `languages.<lang>.version` pin only works once that language's extra input is in `devenv.yaml`, added with `devenv inputs add nixpkgs-python github:cachix/nixpkgs-python --follows nixpkgs` (Python) or `devenv inputs add rust-overlay github:oxalica/rust-overlay --follows nixpkgs` (Rust); otherwise leave the version unset and take nixpkgs' default. Adding devenv to the repository is a decision for the ticket: commit devenv files only when the ticket asks for it, and then on their own. Before each commit, check `git status` for `devenv.*`, `.devenv`, `.envrc` and `.gitignore`, and leave them out unless the ticket asked for them.

Every Run on the Ferro shares one Nix store, and its paths are readable by every other Run. Never put a secret in it: nothing from the environment, a key file or a token into `nix store add`, `builtins.path`, a derivation or a devenv `env`.

## 4. Build test-first

Branch, then follow the `tdd` skill for the work: one test, one implementation, repeat.

```sh
BRANCH="ticket-$N"
git switch "$BRANCH" 2>/dev/null || git switch -c "$BRANCH"
```

A `ticket-N` already on origin is an earlier Run's pushed work (one that timed out): `git switch` checks it out, so continue it from `git log origin/HEAD..HEAD` rather than starting over.

Run the typecheck and the single test file as you go (`devenv shell -- <command>`), and commit each green cycle in the repository's message style (`git log`). Run every build and test command under `timeout` (`timeout 600 <command>` covers one test file): a command that runs out is a hang to find, with the test's own output or logs, never one to run again unchanged.

Before the full suite, push the branch (`git push -u origin "$BRANCH"`), and push again whenever the finish time in your first message is near: when a Run times out its Workspace is wiped, and only pushed commits survive. Then run the full suite once, and `devenv test` when the repository defines checks for it. Then read your own diff (`git diff origin/HEAD...HEAD`).

Done when every acceptance criterion has a passing test (or a reason, in the pull request description, why not) and the full suite is green.

## 5. Push and open the pull request

```sh
git push -u origin "$BRANCH"
```

Create the pull request, assigned to you, requesting `REVIEWERS` in one call so Gitea records them in order. Ferro starts the first reviewer, and each later one after the one before; your pull request needs every one of them. `Closes #n` goes in the body so merging closes the ticket.

```sh
PR=$({ echo "Closes #$N"; echo; cat <<'EOF_PR'
<what changed and why, the seams you tested, anything unproven>
EOF_PR
} | gt pr create --repo "$REPO" --head "$BRANCH" --title "$TITLE" --body-file - --assignee @me --reviewer "$REVIEWERS" --json number --jq .number)
echo "$PR"
```

`TITLE` is the ticket's title.

Done when it prints the pull request's number.

## 6. Comment

The ticket now waits while its pull request is open, so the work continues there. Leave the comment:

```sh
gt issue comment "$N" --repo "$REPO" --body "Opened pull request #$PR, requesting review from $REVIEWERS."
```

## Rework

Your first message says why your pull request came back to you: a reviewer requested changes, or the Merger handed it back from the Merge Queue because the conflict with its base needs a decision of yours, or an edit in a file that merged cleanly, which is a change that goes through review. The Workspace is the pull request's head, detached: stay on it, and push with the command your first message gives, which names the branch. Ferro Escalates after three Rework cycles, a Hand-back counting as one, so settle everything in this one.

1. Read what sent it back. After a reviewer requested changes, the latest review that asked for changes is your list:

```sh
gt pr view "$N" --repo "$REPO" --comments
gt pr review comments "$N" --repo "$REPO"
```

After a Hand-back, the Merger's last comment names the decision, and Ferromancer's dismissal of the approvals (the last `dismiss_review` event) links that comment, or quotes why it refused the Merger's commit:

```sh
gt pr view "$N" --repo "$REPO" --comments
gt api "repos/$REPO/issues/$N/timeline" --jq '[.[] | select(.type == "dismiss_review")] | last | .body'
```

2. After a Hand-back only, merge the base into the branch first, and make the change the Hand-back comment describes. A commit that Ferromancer refused stays on the branch (nothing force-pushes): build on it, or revert it with a commit of your own, and the reviewers see it in the diff. `BASE` is the pull request's base, not assumed to be `main`:

```sh
BASE=$(gt pr view "$N" --repo "$REPO" --json base --jq .base)
git fetch origin
git merge "origin/$BASE"
```

Resolve each conflict so both sides' intent survives, test-first where behaviour changed, then `git add` the files and `git commit --no-edit`. Never rebase or force-push: a rebase rewrites the commits the reviewer read, and the push below refuses it. A review that only names a conflict is no reason for this step: the Merger resolves conflicts in the Merge Queue.

3. Fix each point test-first (the `tdd` skill, the environment of step 3, step 4's `timeout`), commit and push, then run the full suite and push again. The push goes to the same branch, never a new pull request.

4. Request the review again. After a reviewer requested changes: Gitea drops a reviewer's request once they review, so without this the pull request stalls. `AGAIN` is who asked for changes, `PENDING` who still waits behind them; Ferro starts reviewers in the order of their current requests, so withdraw the waiting ones and request all of them again, `AGAIN` first.

```sh
AGAIN=$(gt pr review list "$N" --repo "$REPO" --json author,state,dismissed --jq '[.[] | select(.dismissed | not)] | group_by(.author) | map(last) | map(select(.state == "REQUEST_CHANGES") | .author) | join(",")')
PENDING=$(gt pr view "$N" --repo "$REPO" --json reviewers --jq '.reviewers | join(",")')
[ -z "$PENDING" ] || gt pr review cancel-request "$N" --repo "$REPO" --reviewer "$PENDING"
gt pr review request "$N" --repo "$REPO" --reviewer "$AGAIN${PENDING:+,$PENDING}"
gt pr view "$N" --repo "$REPO" --json reviewers --jq '.reviewers | join(",")'
```

Done when the last line lists `AGAIN` and `PENDING`. An empty `AGAIN` means the review changed since you read it: read it again.

After a Hand-back no reviewer has requested changes, and Ferromancer dismissed every approval, so ask for review again yourself, all the reviewers in their order: the ticket's `## Reviewers` (the ticket is the `Closes #n` of the pull request's description), or, when there is no ticket, the pull request's earlier approvers in the order they approved.

```sh
TICKET=$(gt pr view "$N" --repo "$REPO" --json body --jq .body | sed -n 's/^Closes #\([0-9][0-9]*\).*/\1/p' | head -n1)
if [ -n "$TICKET" ]; then
  REVIEWERS=$(gt issue view "$TICKET" --repo "$REPO" --json body --jq .body | sed -n '/^## Reviewers/,/^## /{/^## /!p}' | sed -n 's/^[0-9][0-9]*\. *\([^ ]*\).*/\1/p' | paste -sd, -)
else
  REVIEWERS=$(gt pr review list "$N" --repo "$REPO" --json author,state --jq '[.[] | select(.state == "APPROVED") | .author] | reduce .[] as $a ([]; if index($a) == null then . + [$a] else . end) | join(",")')
fi
gt pr review request "$N" --repo "$REPO" --reviewer "$REVIEWERS"
gt pr view "$N" --repo "$REPO" --json reviewers --jq '.reviewers | join(",")'
```

Done when the last line lists every reviewer. An empty `REVIEWERS` means neither the ticket nor the approvals name any: Escalate.

5. Comment what you changed for each point:

```sh
gt pr comment "$N" --repo "$REPO" --body-file - <<'EOF_REWORK'
<each review point, or the Merger's decision, and what you did about it>
EOF_REWORK
```

A point you will not address, or cannot: say why in that comment, and Escalate if the reviewer must be overruled.
