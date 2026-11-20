# 90: Runs see Gitea at its root URL

**What to build:** Inside a Run, Gitea is reached on the Run's own loopback (`GITEA_CLI_HOST=http://127.0.0.1:3000`, ticket 19/89), but Gitea's `ROOT_URL` is the public `ferromancer.rootUrl` (e.g. `http://<FerroIP>/gitea/`), which a Run cannot reach. Everything Gitea hands back uses `ROOT_URL`: `clone_url` and `html_url` in API replies, links in comments, and `gt repo clone`, which fails with "clone URL does not match the selected instance". Ticket 47's skills work around it with `git clone "$GITEA_CLI_HOST/ORG/NAME.git"`, but every skill (48 to 50) and every model improvising from an API reply will trip on it. Make the root URL work from inside a Run, e.g. git `url.<rootUrl>.insteadOf=<loopback>` plus a `gt` host alias, or route the root URL's host and path to the forwarded port inside the Run's netns, whichever covers both git and `gt`. Found reviewing ticket 47.

**Blocked by:** 89 (Package gt and log Runs in)

**Status:** ready-for-agent

- [ ] In a Run, `gt repo clone <org>/<repo>` works, and `git clone` of an API reply's `clone_url` works
- [ ] `gt` commands that print or follow `html_url`s work unchanged
- [ ] No new path from a Run to any other guest service (ticket 73's firewall still holds; the `runs` check's isolation asserts still pass)
- [ ] The skills' `git clone "$GITEA_CLI_HOST/..."` workaround is replaced by the plain command in ticket 47's skills, and the `skills-gt` / `flow` checks run it
