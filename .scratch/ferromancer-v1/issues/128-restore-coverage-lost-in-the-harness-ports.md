# 128: Restore coverage lost in the harness ports

**What to build:** Tickets 123–125 moved the `sweep`, `review`, `rework-cap`, `caps` and `flow` VM checks onto the real-Gitea harness (`src/testgitea.rs`). Their rule was that "each assertion of the Python keeps its meaning". Reviewing them assertion by assertion found some that were dropped or weakened, and a few harness checks from tickets 126 and 127 that can pass for the wrong reason. Put each back as strong as the VM had it. Read the deleted scripts with `git show 6a2b4c4:nix/boot-test/<name>.py`. Found reviewing tickets 123–127.

**Blocked by:** 125 (Port the caps and flow checks to the harness)

**Status:** ready-for-agent

- [ ] **Multiple assignees.** As in `sweep.py:175-176`, after the Escalation comment is seen, three *more* passes go by with no second comment. Today the first of the three passes is the one that escalates (`testgitea.rs` around 681).
- [ ] **Rework cap.** Same as above: after the cap's comment is seen, three more passes go by with no repeat and no fourth Rework (`rework-cap.py:18-20`). Today `passes_until` counts the escalating pass among them (around 896).
- [ ] **Unreadable repo:**
  - The skipped list is asserted on every pass of the scenario, including those with `nopr`'s Run live, as the VM's journal check covered them all.
  - Gitea's preconditions are asserted too: `bad/issues` answers 404 and `nopr/pulls` answers 404 (`sweep.py:101,103`).
- [ ] **dev editing its own comment.** A `past_the_mark` comes before it (around 618), so the edit lands after the mark's whole second, and the negative check really tests authorship.
- [ ] **Progress marks.** Exactly one mark row for the repo, not only one for dev/1 (`sweep.py:131`).
- [ ] **Flow order.** The flow test keeps the VM's strict order (`started_at < created_at`) wherever the whole-second stamps allow it. Where they do not, the notes say which, and the test uses an order Gitea records exactly, such as ids or event order.
- [ ] **`clone_url` through `insteadOf`.** The to-spec skill's own clone line still goes through git's `insteadOf` with a ROOT_URL that a Run cannot reach directly (`localhost/gitea` in the VM). Either the harness gives its Gitea such a ROOT_URL plus the same `insteadOf` the guest sets (`nix/guest.nix`, `programs.git.config.url`), or the notes say why `runs.py:116` covers the skill's line.
- [ ] **Unhealthy ghoul.** A scenario has one Agent unhealthy from the start, as `unhealthy_ghoul()` did (its email changed, its token gone). So the "still protects **and provisions**" half of the full-pool scenario (`sweep.py:36-52`) holds again: provisioning retries that Agent on every pass while the pool is full.
- [ ] **Ticket 126's checks:**
  - The Gitea name check matches the whole name, not a prefix: `ferro-gitea-PID-4` must not match `…-PID-43` (`testgitea.rs` around 144).
  - The processes-gone checks also see the hold's shell, whose command line holds `$HOME/../hold` and not the dir (around 1126, 1422): match on something it does hold, or check the process group.
  - A committed test panics with a held Run and shows nothing is left. Today only an explicit `drop` is tested.
- [ ] **Ticket 127's test:**
  - The loop that waits for Gitea's late push update asserts that the update came (around 364-370), so the tampering cannot be undone afterwards.
  - The comment "On today's code the provisioning fails here" (around 380) says what the old code really did.
- [ ] `devenv shell -- cargo test` (twice) and `nix build .#checks.x86_64-linux.cargo-test` pass

## Notes

- From the spec review of `6a2b4c4..c4a52f1` (2026-11-23). Line numbers are at `c4a52f1`.
