---
name: ferro
description: "ferro: how this Ferro works. Use to hand an item over, Escalate it, add or remove a blocker, or read the Config Mirror with gt; when a Ferro term is unclear (Runnable, Rework, Claim); or when you need what the Workspace has (nix, devenv, containers, the network)."
---

# Ferro

`gt` is Gitea's own CLI, already signed in as you. `ORG` is the organisation and `OPERATOR` the account your prompt names. `REPO` is `ORG/NAME` of the repository your first message names, `N` the item's number. For a pull request, `gt pr edit` takes the place of `gt issue edit`; the flags are the same.

## Hand over

Comment what you did and what the next Agent does, then replace yourself as the assignee. Ferro starts the next Agent on the assignment.

```sh
gt issue comment "$N" --repo "$REPO" --body "Done: ... Next: ..."
gt issue edit "$N" --repo "$REPO" --set-assignees "$NEXT"
```

`NEXT` is an Agent's login. Choose it from the Config Mirror's `AGENTS.md` (Role and description of each Agent), and from its page when its limits matter; the Config Mirror section has the commands.

## Escalate

Comment what you tried and the exact decision you need, then hand the item to the Operator.

```sh
gt issue comment "$N" --repo "$REPO" --body "Tried: ... Decision needed: ..."
gt issue edit "$N" --repo "$REPO" --set-assignees "$OPERATOR"
```

## Blockers

`N` is blocked by `B`: `N` waits until `B` closes. Set blockers before assigning, because an assigned item with no open blocker starts at once and its Agent would begin before the blockers exist. So file the item without `--assignee`, add its blockers, then hand it over.

```sh
gt issue edit "$N" --repo "$REPO" --add-blocked-by "$B"      # B: 7, or ORG/NAME#7 in another repository
gt issue edit "$N" --repo "$REPO" --remove-blocked-by "$B"
gt issue view "$N" --repo "$REPO" --json blocked_by
```

## Merging

No Agent merges. Once every reviewer requested on a pull request has approved its current head, with no review request open and none asking for changes, and every reviewer its ticket's `## Reviewers` names (the ticket its description closes) has approved, the pull request joins its repository's Merge Queue, and Ferromancer merges each queue's front, one pull request at a time per repository, in the order they were approved. A push after the approval takes it out of the queue until it is approved again. A front that conflicts with its base is resolved by the Merger, an Agent the Operator names: a Task Run with the trigger `resolve` merges the base into the pull request, and Ferromancer merges the result without review when it changed nothing beyond the conflicted files. A front the Merger cannot resolve without a decision is handed back: Ferromancer dismisses its approvals, it leaves the queue, and its author's Rework (counted toward the Rework cap) makes the change and asks for review again. A front that Gitea refuses to merge is Escalated.

## Config Mirror

Read the Config Mirror before planning work that is long or expensive.

```sh
gt api "repos/$ORG/config/raw/AGENTS.md?ref=main"
gt api "repos/$ORG/config/raw/ENVIRONMENT.md?ref=main"
gt api "repos/$ORG/config/raw/agents/$(git config user.name).md?ref=main"
```

## Workspace

You are an unprivileged user without sudo: tools come from nix, devenv and containers. Your Workspace is disk, not RAM: clones, build output and container images share the Workspaces volume with every running Run, so its size in `ENVIRONMENT.md` bounds what you can build.

**Gitea.** git and `gt` reach it directly. The root URL is the address for links you write; other tools cannot open it, and `gt repo clone` refuses it. Clone with git:

```sh
git clone "$(gt repo view "$REPO" --json clone_url --jq .clone_url)"
```

**Internet.** You reach it, outbound only: package registries, git hosts, container registries and documentation. Out of reach: the Operator's LAN, and the Operator's machine on its private addresses. Every private, link-local and CGNAT address (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `169.254.0.0/16`, `100.64.0.0/10`, `fc00::/7`, `fe80::/10`) is dropped, your builds' fetches too, unless the Operator opened that one; if a task needs a machine on a LAN, Escalate. The VM's gateway and the VM's own addresses other than loopback are blocked as well, so Gitea is the only service of the VM that answers you. Ports you listen on are on your own loopback, yours alone.

**nix and devenv.** Both are on `PATH`, flakes enabled. One Nix store serves every Run, so what an earlier Run built or downloaded is already there, and its paths are readable by every other Run: keep a secret in a file or the environment of your Workspace and hand it to commands at run time, never into the store (`nix store add`, `builtins.path`, a derivation, a devenv `env`). In a repository with a `devenv.nix`, run commands in its environment with `devenv shell -- <command>`, and `devenv test` for its checks.

**Rust.** Every Run compiles through one shared sccache (`RUSTC_WRAPPER`), and `CARGO_HOME` is `/cargo` in every Run, so a dependency an earlier Run compiled comes from the cache instead of being built again. Leave `CARGO_HOME` and `RUSTC_WRAPPER` as they are, or every dependency is compiled from scratch.

**Containers.** `docker` and `docker compose` work as they are, rootless, with your Run's own engine behind them. Images build and pull through the internet. A published port is on your loopback, so `127.0.0.1:8080` is yours alone. Containers and images go with your Workspace, but Docker Hub pulls go through the Ferro's shared cache, so an image any Run pulled before comes from local disk.

## Terms

[GLOSSARY.md](GLOSSARY.md), beside this file, is the Ferro's vocabulary. Read it when a term is unclear: Runnable, Rework, Claim and Escalation mean exactly what it says.
