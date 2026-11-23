# 128: Restore coverage lost in the harness ports

**What to build:** Tickets 123–125 moved the `sweep`, `review`, `rework-cap`, `caps` and `flow` VM checks onto the real-Gitea harness (`src/testgitea.rs`). Their rule was that "each assertion of the Python keeps its meaning". Reviewing them assertion by assertion found some that were dropped or weakened, and a few harness checks from tickets 126 and 127 that can pass for the wrong reason. Put each back as strong as the VM had it. Read the deleted scripts with `git show 6a2b4c4:nix/boot-test/<name>.py`. Found reviewing tickets 123–127.

**Blocked by:** 125 (Port the caps and flow checks to the harness)

**Status:** done

- [x] **Multiple assignees.** As in `sweep.py:175-176`, after the Escalation comment is seen, three *more* passes go by with no second comment. Today the first of the three passes is the one that escalates (`testgitea.rs` around 681).
- [x] **Rework cap.** Same as above: after the cap's comment is seen, three more passes go by with no repeat and no fourth Rework (`rework-cap.py:18-20`). Today `passes_until` counts the escalating pass among them (around 896).
- [x] **Unreadable repo:**
  - The skipped list is asserted on every pass of the scenario, including those with `nopr`'s Run live, as the VM's journal check covered them all.
  - Gitea's preconditions are asserted too: `bad/issues` answers 404 and `nopr/pulls` answers 404 (`sweep.py:101,103`).
- [x] **dev editing its own comment.** A `past_the_mark` comes before it (around 618), so the edit lands after the mark's whole second, and the negative check really tests authorship.
- [x] **Progress marks.** Exactly one mark row for the repo, not only one for dev/1 (`sweep.py:131`).
- [x] **Flow order.** The flow test keeps the VM's strict order (`started_at < created_at`) wherever the whole-second stamps allow it. Where they do not, the notes say which, and the test uses an order Gitea records exactly, such as ids or event order.
- [x] **`clone_url` through `insteadOf`.** The to-spec skill's own clone line still goes through git's `insteadOf` with a ROOT_URL that a Run cannot reach directly (`localhost/gitea` in the VM). Either the harness gives its Gitea such a ROOT_URL plus the same `insteadOf` the guest sets (`nix/guest.nix`, `programs.git.config.url`), or the notes say why `runs.py:116` covers the skill's line.
- [x] **Unhealthy ghoul.** A scenario has one Agent unhealthy from the start, as `unhealthy_ghoul()` did (its email changed, its token gone). So the "still protects **and provisions**" half of the full-pool scenario (`sweep.py:36-52`) holds again: provisioning retries that Agent on every pass while the pool is full.
- [x] **Ticket 126's checks:**
  - The Gitea name check matches the whole name, not a prefix: `ferro-gitea-PID-4` must not match `…-PID-43` (`testgitea.rs` around 144).
  - The processes-gone checks also see the hold's shell, whose command line holds `$HOME/../hold` and not the dir (around 1126, 1422): match on something it does hold, or check the process group.
  - A committed test panics with a held Run and shows nothing is left. Today only an explicit `drop` is tested.
- [x] **Ticket 127's test:**
  - The loop that waits for Gitea's late push update asserts that the update came (around 364-370), so the tampering cannot be undone afterwards.
  - The comment "On today's code the provisioning fails here" (around 380) says what the old code really did.
- [x] `devenv shell -- cargo test` (twice) and `nix build .#checks.x86_64-linux.cargo-test` pass

## Notes

- From the spec review of `6a2b4c4..c4a52f1` (2026-11-23). Line numbers are at `c4a52f1`.

### What was restored

- **Multiple assignees / Rework cap.** The wait for the Escalation's and the cap's comment is a Gitea write, not a row, so it is not `passes_until`'s SQL:
  `passes_until_listed` (a new helper) passes until the listing holds the comment, and then three more passes. The pass that makes the comment is no longer
  one of the three, where it was both in the Escalation test and in `the_rework_cap`'s `passes_until(…, 7)`.
- **Unreadable repo.** `passes_skipping` is a pass whose return is asserted: two before the Runs start, and two more once `nopr`'s Run is live, as the VM's
  `journalctl` check covered every sweep of the scenario. Gitea's preconditions are asserted too: `bad/issues` and `nopr/pulls` answer 404.
- **dev editing its own comment.** A `past_the_mark` comes first, so the edit's stamp is past the mark's and it is the authorship that is tested.
- **Progress marks.** One row for the repo (`repo = 'ferro/quiet'`), not one for `dev`/`1`.
- **Flow order.** The two waits with seconds between them keep the VM's strict `started_at > merged_at` / `> closed_at`. The third cannot: Gitea's stamps
  have whole seconds and the fake Pi files the tickets a couple of hundred milliseconds into the Run that starts it, so `started_at < created_at` is never
  true there. It reads Gitea's ids instead, and the Run's own output: the PRD's `id` before its tickets' (one sequence for issues and pull requests), and
  the earliest plan Run is the one whose step printed `planned=#3,#4`, so the tickets are that Run's, filed after it started.
- **`clone_url` through `insteadOf`.** The harness's Gitea now has the guest's ROOT_URL (`const ROOT_URL`, `http://localhost/gitea/`) and the guest's
  `PUBLIC_URL_DETECTION = never`: without that setting Gitea builds absolute URLs from the request's Host header, and the clone URL came out as
  `http://127.0.0.1:<port>/gitea/…`, a Run's own address (found doing this). `tests/fake-ferro-run.sh` takes the loopback address and the ROOT_URL and
  writes the guest's `url.<loopback>/.insteadOf` into each Run's global git config (`nix/guest.nix`, `programs.git.config.url`). `flow-pi.py` now asserts
  the API's `clone_url` is the repository's `html_url` + `.git`, under the ROOT_URL and not the address the Run can reach, and then clones it: nothing
  listens on `http://localhost/gitea` here, so the to-spec skill's own clone line passing is the `insteadOf`.
- **Unhealthy ghoul.** `agents()` has a `ghoul`, and the full-pool scenario makes it unhealthy from the start as `unhealthy_ghoul()` did: its Gitea email
  is no longer ours and its token row goes, then a restart (the VM's `systemctl restart`) so that the pass provisions every Agent again — a healthy one is
  not looked at by a later pass. With the pool full, two passes each write `reason = 'not retried'` and assert a pass overwrote it: provisioning retried the
  ghoul on every pass, which is the "protects **and provisions**" half.
- **Ticket 126.** The Gitea name check matches the whole name (`{app}"`, the way Gitea quotes it into `<meta og:title content=…>`), so `…-4` cannot match
  `…-43`. The processes-gone checks read the helper's `pid-<id>` and check the Run's process group (`pgrep -ag`), with a control that the hold's shell *is*
  in it while the Run is held — its command line holds `$HOME/../hold`, never the test's directory. `a_panicking_test_leaves_nothing_of_its_held_run` is
  the committed panic: the Ferro is held in a task that panics, its unwind runs `Drop for Ferro` (`stop-all`), and the directory and the group are gone.
- **Ticket 127.** The wait for Gitea's late push update is `wait_on(…, 1, 5)`, which panics if the update never lands, so the tampering cannot happen first
  and be undone behind it. The comment says what the old code did.
- Times. Warm `devenv shell -- cargo test`: **59.5 s and 58.4 s**, 69 tests in the bin suite (68 before: the panicking test is the one added), 6 + 2 beside
  it; before, ticket 125's 56 s and 54 s. `nix build -L --no-link .#checks.x86_64-linux.cargo-test`: checkPhase **1 m 16 s**, green. The delivery flow test
  alone is ~39 s. No VM check was touched: `nix/boot-test/flow-pi.py` is the harness's own script since ticket 125, and `tests/fake-ferro-run.sh` is the
  tests' helper, so there is no VM check to rerun for this ticket.
