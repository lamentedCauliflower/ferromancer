---
name: domain-modeling
description: Build and sharpen a repository's domain model, writing GLOSSARY.md and ADRs into git. Use when terminology is fuzzy or conflicts with the glossary, a term or decision has settled, or you edit GLOSSARY.md or docs/adr.
---

# Domain modeling

Change the model, not just read it: challenge terms, invent edge-case scenarios, and write each glossary entry and decision down the moment it settles. A repository's docs are `GLOSSARY.md` at its root and `docs/adr/NNNN-slug.md`, created only when there is something to write. A `GLOSSARY-MAP.md` at the root lists a repository with several contexts, each with its own glossary and `docs/adr/`; use the one your topic belongs to.

## While you work

- **Challenge against the glossary.** A term that conflicts with `GLOSSARY.md` gets called out at once: "The glossary defines 'cancellation' as X, but you seem to mean Y. Which?"
- **Sharpen fuzzy language.** A vague or overloaded term gets a precise canonical one: "'account': the Customer or the User?"
- **Test with scenarios.** For a domain relationship, invent concrete scenarios that probe the edges and force precise boundaries.
- **Cross-reference with code.** When the Operator says how something works, check the code. A contradiction is a question: "The code cancels whole Orders, but you said partial cancellation is possible. Which is right?"
- **Update `GLOSSARY.md` inline**, in the format of [GLOSSARY-FORMAT.md](./GLOSSARY-FORMAT.md). It holds terms only, no implementation details, specs or scratch notes.
- **Offer an ADR** only when the decision is hard to reverse, surprising without context and the result of a real trade-off. Format: [ADR-FORMAT.md](./ADR-FORMAT.md).

## Commit the docs

Docs live in the repository and `main` takes no direct pushes, so they travel on a branch with a pull request. `ORG` is your organisation (`gt org list --json name --jq '.[0].name'`), `NAME` the repository, `REVIEWER` a reviewer chosen from the `config` repository's Agent list.

```sh
git clone $(gt repo view $ORG/$NAME --json clone_url --jq .clone_url) && cd "$NAME"
git switch -c docs/<slug>
# edit GLOSSARY.md and docs/adr/, then:
git add GLOSSARY.md docs/adr && git commit -m "docs: <what changed>"
git push -u origin docs/<slug>
gt pr create --head docs/<slug> --title "docs: <what changed>" --body "<why>" --assignee @me --reviewer "$REVIEWER" --no-input
```

Without a repository yet, keep the terms and decisions in the conversation until `to-spec` creates it, then commit them this way. Do not wait for the merge: the PRD names the pull request and spells out any new term, so the planner has the vocabulary before it lands.

## Rework

A reviewer requested changes on your pull request, and your first message names it with the trigger `rework`. Gitea needs you assigned to it, which the command above does. The Workspace is the pull request's head, detached: stay on it, and push with the command your first message gives, which names the branch. Ferro Escalates after three Rework cycles, so settle everything the review raises in this one.

1. Read the review and its inline comments; the latest one that asked for changes is your list. `REPO` is `ORG/NAME`, `N` the pull request's number.

```sh
gt pr view "$N" --repo "$REPO" --comments
gt pr review comments "$N" --repo "$REPO"
```

2. Fix each point in `GLOSSARY.md` or `docs/adr/`, commit and push to the same branch, never a new pull request.

3. Request the review again, or the pull request stalls. Gitea drops a reviewer's request once they review. `AGAIN` is who asked for changes, `PENDING` who still waits behind them; withdraw the waiting ones and request all of them again, `AGAIN` first.

```sh
AGAIN=$(gt pr review list "$N" --repo "$REPO" --json author,state,dismissed --jq '[.[] | select(.dismissed | not)] | group_by(.author) | map(last) | map(select(.state == "REQUEST_CHANGES") | .author) | join(",")')
PENDING=$(gt pr view "$N" --repo "$REPO" --json reviewers --jq '.reviewers | join(",")')
[ -z "$PENDING" ] || gt pr review cancel-request "$N" --repo "$REPO" --reviewer "$PENDING"
gt pr review request "$N" --repo "$REPO" --reviewer "$AGAIN${PENDING:+,$PENDING}"
```

4. Comment what you changed for each point, or why you will not (Escalate if the reviewer must be overruled):

```sh
gt pr comment "$N" --repo "$REPO" --body-file - <<'EOF_REWORK'
<each review point and what you did about it>
EOF_REWORK
```
