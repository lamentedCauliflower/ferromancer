# 42: Cancel a Run

**What to build:** The Operator can cancel a running Run from its detail view. Its unit is killed, the Run is recorded as cancelled, the Claim is released, and a comment is posted on the item.

**Blocked by:** 32 (Run timeout kills the cgroup), 40 (Run detail for finished Runs)

**Status:** done

- [x] A cancel button on a running Run stops it within seconds
- [x] The Run is recorded as cancelled, and no processes remain
- [x] The item gets a comment saying the Run was cancelled

## Notes

- `POST /api/runs/{id}/cancel` (`runs::cancel`), behind the session and the CSRF layer like every state change. 404: no such Run; 409: not `starting` or `running` (a finished Run, or one that ended another way meanwhile); 200 `{"state": "cancelled"}` once the row is written (it waits, polling, up to 15 s; 202 if still live after that). A second cancel of a Run being cancelled joins the wait. A Chat Run is cancelled the same way (it has no item, so no comment, mark or Claim).
- `Supervisor::cancel` signals the Run's driver through a `Notify` held in `cancels` (run id to signal, there while `launch`'s task drives the Run). The task then runs `ferro-run stop` (ticket 32's fast path: SIGTERM, SIGKILL after 5 s) until the driver sees Pi's stream end, which is when `ferro-run start` has exited and wiped the Workspace; a single stop would miss a Run still waiting for the previous wipe, whose unit does not exist yet. 30 tries, then the driver is dropped. The Run is then recorded `cancelled` with `exit_reason` `cancelled by the Operator` and an end time, and ends through the normal path: row, comment, mark, Claim release, Workspace back to the pool.
- Comment: `scheduler::comment_if_silent` posts `Run N was cancelled by the Operator. [run N](.../runs/N)` for a cancelled Run, whatever the Agent said, and not the "without a comment" one (so exactly one comment). It is posted as the Agent, like every Ferromancer comment: as the Operator's own user it would be a change by someone else and wake the item at once.
- Re-run (superseded: `cancelled` leaves no mark again and is not a last Run, so a cancel is a restart: a still-Runnable item starts a fresh Run at the next sweep, and the Operator stops it for good by unassigning it): `runnable::leaves_mark("cancelled")` is now true, reversing ticket 27's note. The spec exempts only interrupted Runs from the no-progress rule, and an Operator who cancels means "stop working on this": with no mark the item would be Runnable again at the next sweep and cancel would be useless. The mark is taken after the cancel comment (the Agent's own words, no change), so the Agent stays off the item until someone else (the Operator, usually) changes it. A cancelled Rework still counts as a cycle toward the cap.
- UI: a "Cancel Run" button on the Run page while the Run is live, behind `confirm()`; it POSTs and reloads the Run, so the page shows the new state (a 409 just reloads; other failures show a banner).
- Tests: `web` (a Run started by hand, cancelled twice at once; a Task Run held in its sleep: 401 without a session, 403 without same-origin proof, 405 for a GET, then cancelled within 10 s, state `cancelled`, no process, unit or Workspace left, Claim free, exactly `Run started` and the cancel comment from the Agent, 409 on a second cancel, no new Run over several sweeps, one new Run after an Operator comment, cancelled and left alone again); `question-card` also drives the Run page against a mock API (no button on a finished Run; declining the confirm posts nothing; confirming POSTs `/api/runs/8/cancel` and the page shows `cancelled`). `runs` asserts the Claim's release with a wait: it follows the comment and mark (ticket 86) and raced under a loaded host.
