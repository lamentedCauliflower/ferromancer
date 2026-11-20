# 93: Split the sweep check

**What to build:** Since ticket 91 the `sweep` VM check takes about 633 s, the slowest of the parallel checks by far (the next is about 300 s), so it sets the wall time of every full verification in the loop. Split it into two or three themed checks the way ticket 82 split `boot`, e.g. claims and parking; review, Rework and the cap; Escalations and edge repos. Found reviewing ticket 91.

**Blocked by:** 91 (Rework for non-implementer pull requests)

**Status:** done

- [x] No check takes more than about 350 s of test script
- [x] Every assertion in `sweep` survives in exactly one new check, unweakened; a mapping goes in the commit message
- [x] All checks built together are faster in wall time than before; report both

**Done:** `sweep` is now three checks, each a fresh VM with the same prelude (`nix/boot-test/prelude.py`) and one script per check:

- `sweep`: blocked issue and Claims, a full pool, parking, a stacked pull request, unreadable repos, multiple assignees, the no-progress rule.
- `review`: the review trigger, reviewers in series, Rework, two reviewers through Rework with a reviewer that pushes.
- `rework-cap`: the Rework cap for an implementer's and an owner's pull request.

Test script: the old `sweep` took 618 s (built with nine others); the new ones 214 s, 209 s and 208 s. All checks built together (`--rebuild`, max-jobs 14): 10:42 before, 4:41 after, now set by `runs` (279 s of script). Each passes twice.

Two latent races showed up (the old `sweep` passed them by luck) and the test now avoids both with `paused()` in the prelude, which freezes the backend with SIGSTOP around the commands: Gitea adds the reviewers of one request one at a time, so a sweep in between sees only the first (`rev2` was told "your approval completes the review"), and a sweep that listed the org before `nopr` had pull requests disabled reads it as having them. The first is a product race (a reviewer of a series can be started alone, and could merge before the next is requested).
