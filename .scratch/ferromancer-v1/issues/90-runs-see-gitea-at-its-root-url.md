# 90: Runs see Gitea at its root URL

**What to build:** Inside a Run, Gitea is reached on the Run's own loopback (`GITEA_CLI_HOST=http://127.0.0.1:3000`, ticket 19/89), but Gitea's `ROOT_URL` is the public `ferromancer.rootUrl` (e.g. `http://<FerroIP>/gitea/`), which a Run cannot reach. Everything Gitea hands back uses `ROOT_URL`: `clone_url` and `html_url` in API replies, links in comments, and `gt repo clone`, which fails with "clone URL does not match the selected instance". Ticket 47's skills work around it with `git clone "$GITEA_CLI_HOST/ORG/NAME.git"`, but every skill (48 to 50) and every model improvising from an API reply will trip on it. Make the root URL work from inside a Run, e.g. git `url.<rootUrl>.insteadOf=<loopback>` plus a `gt` host alias, or route the root URL's host and path to the forwarded port inside the Run's netns, whichever covers both git and `gt`. Found reviewing ticket 47.

**Blocked by:** 89 (Package gt and log Runs in)

**Status:** done

- [ ] In a Run, `gt repo clone <org>/<repo>` works, and `git clone` of an API reply's `clone_url` works
- [ ] `gt` commands that print or follow `html_url`s work unchanged
- [x] No new path from a Run to any other guest service (ticket 73's firewall still holds; the `runs` check's isolation asserts still pass)
- [x] The skills' `git clone "$GITEA_CLI_HOST/..."` workaround is replaced by the plain command in ticket 47's skills, and the `skills-gt` / `flow` checks run it

## Notes

- Chosen: a system git config in the guest (`nix/guest.nix`): `url."http://127.0.0.1:3000/".insteadOf = <rootUrl>`. A Run's git (clone, fetch, push) reaches Gitea on its own loopback for any URL Gitea hands out, with the Run's credential helper. No new listener, port or route, so ticket 73's firewall is untouched.
- `gt repo clone` still fails ("clone URL does not match the selected instance"): `gt` matches a clone URL's scheme, host and path prefix against the instance it connects to, so the instance would have to be the root URL, and a Run can only reach it through a listener there (pasta forwarding to nginx opens `/` and the backend; Gitea itself does not serve under `/gitea/`). Rejected, so the first criterion is half met: `git clone` of an API reply's `clone_url` works, `gt repo clone` does not.
- Skills (to-spec, domain-modeling) now `git clone $(gt repo view $ORG/$NAME --json clone_url --jq .clone_url)`; to-spec says why not `gt repo clone`. `flow` runs the to-spec line as it stands in `SKILL.md`; `runs` asserts in a Task Run that `gt` prints the root URL as `html_url` and `clone_url`, that `git clone` of the `clone_url` works, and that `gt repo clone` refuses.
- Second criterion: printing `html_url`s is unchanged (asserted). Following one from a Run is not possible (the root URL is unreachable there), as before.
