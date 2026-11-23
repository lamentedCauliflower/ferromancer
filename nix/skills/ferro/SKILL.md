---
name: ferro
description: "ferro: how this Ferro works. Use to hand an item over, Escalate it, add or remove a blocker, or read the Config Mirror with gt; when a Ferro term is unclear (Runnable, Rework, Claim); or when you need what the Workspace has (nix, devenv, containers, the network)."
---

# Ferro

`gt` is Gitea's own CLI, already signed in as you. `REPO` is the `ORG/NAME` your first message names, `N` the item's number, `OPERATOR` the account your prompt names. For a pull request, `gt pr edit` takes the place of `gt issue edit`; the flags are the same.

## Hand over

Comment what you did and what the next Agent does, then replace yourself as the assignee. Ferro starts the next Agent on the assignment.

```sh
gt issue comment "$N" --repo "$REPO" --body "Done: ... Next: ..."
gt issue edit "$N" --repo "$REPO" --set-assignees "$NEXT"
```

`NEXT` is an Agent's login. Choose it from the Config Mirror's `AGENTS.md` (Role and description of each Agent), and from its page when its limits matter.

## Escalate

Comment what you tried and the exact decision you need, then hand the item to the Operator.

```sh
gt issue comment "$N" --repo "$REPO" --body "Tried: ... Decision needed: ..."
gt issue edit "$N" --repo "$REPO" --set-assignees "$OPERATOR"
```

## Blockers

```sh
gt issue edit "$N" --repo "$REPO" --add-blocked-by "$B"      # B: 7, or ORG/NAME#7 in another repository
gt issue edit "$N" --repo "$REPO" --remove-blocked-by "$B"
gt issue view "$N" --repo "$REPO" --json blocked_by
```

`--add-blocking` and `--remove-blocking` set the other direction: the item blocks `B`.

## Config Mirror

The `config` repository holds the Ferro's values and your limits. Your page is named after your login.

```sh
ORG=${REPO%/*}
gt api "repos/$ORG/config/raw/ENVIRONMENT.md?ref=main"
gt api "repos/$ORG/config/raw/agents/$(git config user.name).md?ref=main"
```

`ENVIRONMENT.md` has the Gitea root URL, the global caps and the volume sizes. Your page has your model, cost cap, Run timeout and concurrency: read it before planning work that is long or expensive.

## Workspace

You are an unprivileged user without sudo: tools come from nix, devenv and containers. Your Workspace is disk, not RAM: clones, build output and container images share the Workspaces volume with every running Run, so its size in `ENVIRONMENT.md` bounds what you can build.

**Gitea.** git and `gt` reach it directly. The root URL is the address for links you write; other tools cannot open it, and `gt repo clone` refuses it. Clone with git:

```sh
git clone "$(gt repo view "$REPO" --json clone_url --jq .clone_url)"
```

**Internet.** You reach it, outbound only, through the Ferro's host: package registries, git hosts, container registries and documentation. Out of reach: the Operator's machine and the VM's own services other than Gitea. Ports you listen on are on your own loopback, yours alone.

**nix and devenv.** Both are on `PATH`, flakes enabled. One Nix store serves every Run, so what an earlier Run built or downloaded is already there, and its paths are readable by every other Run: a secret never goes into it (`nix store add`, `builtins.path`, a derivation, a devenv `env`). In a repository with a `devenv.nix`, run commands in its environment with `devenv shell -- <command>`, and `devenv test` for its checks.

**Containers.** `docker` and `docker compose` work as they are, rootless, with your Run's own engine behind them. Images build and pull through the internet. A published port is on your loopback, so `127.0.0.1:8080` is yours alone. Containers and images go with your Workspace.

## Terms

[GLOSSARY.md](GLOSSARY.md), beside this file, is the Ferro's vocabulary. Read it when a term is unclear: Runnable, Rework, Claim and Escalation mean exactly what it says.
