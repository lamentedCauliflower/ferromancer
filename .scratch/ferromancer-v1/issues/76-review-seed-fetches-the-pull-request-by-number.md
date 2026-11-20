# 76: Review seed fetches the pull request by number

**What to build:** A review Workspace is seeded only from `refs/pull/<N>/head`, where N is the PR number Ferromancer read from Gitea, never from the PR's head branch name. Today ticket 23 passes `head.ref`, a branch name the implementer Agent chooses, through `sudo`, `ferro-run` and `systemd-run`'s command line into `git fetch origin "$6"`. systemd expands `%` specifiers and `${}` in that command line. A branch name beginning with `-` could also be read by `git fetch` as an option (e.g. `--upload-pack=<cmd>`), running code in the reviewer's Workspace, which holds the reviewer's token and can approve and merge. Found reviewing ticket 23.

**Blocked by:** 23 (Review trigger and reviewer merge (single reviewer))

**Status:** ready-for-agent

- [ ] The seed's checkout argument is built only from the PR number (`refs/pull/<N>/head`), for both branch and AGit PRs, and no string taken from Gitea reaches the Run's command line except values Ferromancer validated (repo name, Agent name)
- [ ] `git fetch` is given `--` or an equivalent before the refspec
- [ ] The reviewer's Workspace still has the PR head checked out, and the boot VM test's review flow still passes
- [ ] A VM test opens a PR from a branch named with `%`, `$` and a leading `-` where Gitea allows it (or the nearest name Gitea accepts) and shows the review Run checks out the right commit with nothing expanded or run
