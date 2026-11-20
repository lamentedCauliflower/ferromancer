# 89: Package gt and log Runs in

**What to build:** The Role skills (tickets 47 to 50) and the spec have Agents use `gt`, the official Gitea CLI (gitea-cli, `gitea.dev/cli`, v2.0.0, binary `gt`, needs Gitea 28+). nixpkgs' `gt` is an unrelated USB tool, and ticket 14 left `gt` login as a follow-up "once it is packaged". No ticket packages it, so today no Run has it. Package gitea-cli in Nix (source in `.cache/research/gitea-cli/src`, read only; pin a release by hash), put it on every Run's `PATH`, and authenticate it as the Run's Agent with no token on disk where another pool user or a later Run could read it, e.g. `GITEA_TOKEN` plus `GITEA_CLI_HOST` in the Run's environment (env credentials are never persisted), pointing at Gitea on the Run's own loopback port from ticket 19.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue), 19 (Each Run gets its own pasta namespace)

**Status:** ready-for-agent

- [ ] `gt` (gitea-cli, pinned) is built in Nix and on every Task Run and Chat Run's `PATH`; nixpkgs' USB `gt` is not
- [ ] In a Run, `gt api user` (or equivalent) reports the Run's Agent, and `gt issue list --repo <org>/<repo> --json number` works against Ferro's Gitea through the Run's loopback port
- [ ] The token never appears in a file in the Workspace, in `ps` output of another user, or in the Run's transcript
- [ ] The skills' and prompts' `gt` usage is checkable: `gt --version` and `gt schema` work offline in the VM
- [ ] A VM test covers the above, and ticket 14's and 19's `gt` criteria are ticked if now met
