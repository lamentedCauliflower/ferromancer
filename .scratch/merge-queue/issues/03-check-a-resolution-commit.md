# 03: Ferromancer tells an acceptable Resolution commit from any other push

**What to build:** A Resolution's commit merges without review ([ADR 0005](../../../docs/adr/0005-conflicts-resolved-unreviewed-in-the-merge-queue.md)). Before Ferromancer merges one, it must therefore check that the pull request's new head carries the conflict's resolution and nothing else. This ticket builds that check on its own. Ticket 04 calls it when a Resolution ends, and ticket 05 quotes its rejection in a Hand-back.

The check takes the approved head, the base head and the new head. It accepts the new head or rejects it with a reason.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] It accepts only a single merge commit whose parents are exactly the approved head (first) and the base head (second). That is what `git merge origin/<base>` makes on the pull request's head. It rejects extra commits, a missing commit, any other parent, and a commit that is not a merge.
- [x] Every path that git's automatic merge of the approved head and the base settled without a conflict must be identical in the new head's tree to the automatic result, content and mode. No path may be added or removed outside the conflicted paths. The conflicted paths may hold anything.
- [x] A rejection names its cause (the parent that is wrong, or each path that differs) in plain words that a Hand-back comment can quote as they are.
- [x] It runs in the backend, with no Workspace and no network beyond Gitea. Decide how it reads the commits (a fetch into a scratch bare repository, or Gitea's repository on disk read-only) and say why in the Notes. Whatever it creates is cleaned up after each check.
- [x] Tests on fixture repositories, one case each:
  - accepted: a resolution that keeps both sides;
  - accepted: a resolution that takes one side of a conflicted file whole;
  - rejected: an extra edit in a file that merged cleanly;
  - rejected: a new file;
  - rejected: a deleted file;
  - rejected: a mode change outside the conflicted files;
  - rejected: a resolution followed by a second commit;
  - rejected: a merge of an older base;
  - rejected: swapped parents;
  - rejected: a single-parent commit.

## Notes

- Where: `src/resolution.rs`, `check(g, repo, approved, base, new) -> Result<Check>` with `Check::{Accepted, Rejected(String)}`; an `Err` is a check that could not run (git or Gitea failed), never a rejection, so ticket 04 must not treat it as one. `#[allow(dead_code)]` until 04 and 05 call it. Nothing is wired into the sweep.
- Single merge commit: `git rev-list --parents -n1 <new>` must give exactly two parents, `approved` then `base`. A commit that is not a merge, or a merge plus a later commit, or an octopus, is "not a merge commit ... it has N parent(s)"; a wrong first or second parent is named ("The first parent of the new head is X, not the approved head Y."), and swapped parents name both. Tests: `a_resolution_followed_by_a_second_commit_is_rejected`, `a_merge_of_an_older_base_is_rejected`, `swapped_parents_are_rejected`, `a_single_parent_commit_is_rejected`.
- Trees: `git merge-tree --write-tree -z --name-only <approved> <base>` gives git's automatic tree and the conflicted paths (exit 1 when there are some; any other exit is an `Err`). `git diff-tree -r -z --raw --no-renames <that tree> <new>^{tree}` lists every path that differs, with modes; paths in the conflicted set are skipped, every other one is a rejection line (added, deleted, or content and/or mode changed, naming both modes). A path that was moved shows as a delete plus an add, so it is rejected. Tests: `an_extra_edit_in_a_file_that_merged_cleanly_is_rejected`, `a_new_file_is_rejected`, `a_deleted_file_is_rejected`, `a_mode_change_outside_the_conflicted_files_is_rejected`, and the two accepted ones (`a_resolution_that_keeps_both_sides_is_accepted`, `a_resolution_that_takes_one_side_whole_is_accepted`). Mutation check: with the conflicted-path skip forced on, the four tree rejections go red.
- Rejection words: one line per cause, each starting `- `, paths in backticks, quotable in a Hand-back as they are (the tests assert on the wording).
- How it reads the commits (decision): a fetch into a scratch bare repository, not Gitea's repository on disk. Evidence: Gitea's NixOS module makes `repositoryRoot` and `stateDir` 0750 `gitea:gitea` (`nixos/modules/services/misc/gitea.nix`, tmpfiles rules), and `nix/guest.nix` makes `ferromancer` a system user in its own group only, so the backend cannot read them; granting that (group membership) would give the process that holds the Operator's token raw read access to every repository and tie it to Gitea's on-disk layout. The fetch needs only the Operator's token over Gitea's loopback HTTP, the same route the backend already uses (`Gitea::base`, with `/api/v1` stripped). `git` was not on the service's PATH (`path = [ runHelper "/run/wrappers" ]`, and `programs.git.enable` only reaches the system profile), so `nix/guest.nix` adds `pkgs.git` to the unit's path. The local git is 2.56 (`merge-tree --write-tree` needs 2.38, `GIT_CONFIG_COUNT` 2.31, `GIT_CONFIG_GLOBAL` 2.32); the unit's git is nixpkgs' current one, and `cargo-test` runs the tests with `pkgs.git` in `nativeCheckInputs` (already there).
- Fetch by id: the three ids are fetched by their full hex id (validated first, so an id can never be an option to git). Gitea answers (protocol v2 allows a want of any object); the scenario test proves it, and an id Gitea lacks is an `Err`.
- Token: never in an argument or a file. git gets `GIT_CONFIG_COUNT`/`KEY`/`VALUE` in its environment: an empty `credential.helper` (forgets the system's) and one that echoes `$FERRO_GIT_USER` and `$FERRO_GIT_TOKEN`, both in the environment of git and its helper alone (as the Runs' token in `src/supervisor.rs`). The clone URL has no credentials. `GIT_CONFIG_GLOBAL=/dev/null` and `GIT_TERMINAL_PROMPT=0` are set. The token appearing in no process list is by construction, not asserted by a test.
- Cleanup: the scratch directory is `$FERRO_SCRATCH_DIR` (default the system temp dir; the guest sets `/state/ferromancer/scratch`, because the guest's root and `/tmp` are tmpfs, ADR 0001, and a repository can be large), 0700, one directory per check, removed by a `Drop` guard, so also on an error and when the future is cancelled (git is `kill_on_drop`). A crash leaves one behind; the tmpfiles `D` rule removes what is in the directory at boot. The whole check gives up after 300 s.
- Gitea test: `testgitea::a_resolution_is_checked_from_gitea_and_the_scratch_repository_is_removed` merges `trunk` into a pull request's head as the Agent would, pushes it, and the check accepts it from Gitea; the scratch directory is empty after that, after a fetch that fails (an id Gitea does not have) and after an id that is not a commit id (`--upload-pack=x`), which never reaches git.
- Not done / ceilings: a full fetch of the repository's history per check (`ponytail:` comment; a persistent bare mirror if it gets slow); a conflicted path that is a directory on one side is compared by its files, which can reject a resolution that git would call a directory/file conflict (conservative: it goes to the author's review).
