# 115: Remaining sweep sleeps use sweeps(n)

**What to build:** Ticket 114 gave the checks `sweeps(n)` and converted `sweep` and `boot`. The other checks still sleep for "N sweeps go by": `web` (28 s), `review` (20 s), `caps` (18 s), `rework-cap` (14 s) and `flow` (7 s). Convert them the same way, so no check waits on the clock for a sweep.

**Blocked by:** 114 (Sweep on request for the checks)

**Status:** ready-for-agent

- [ ] Every sleep in `web.py`, `review.py`, `caps.py`, `rework-cap.py` and `flow.py` that stands for sweeps going by is `sweeps(n)`, with `n` as in ticket 114 (the comment's count, else the sleep over the 2 s interval, rounded up); `caps.py`'s loops that sleep 2 s and assert each time become one `sweeps(1)` per iteration
- [ ] `webhook.py` keeps its sleeps (the periodic pass is 600 s away there, and they wait for webhook deliveries, not sweeps); add a one-line comment there saying so, so nobody converts them later
- [ ] Afterwards `grep -n 'ferro.sleep' nix/boot-test/*.py` lists only sleeps with a comment saying what they wait for that is not a sweep
- [ ] Each converted assertion still guards what it guarded: where a Run must be live during the sweeps, the check holds it (`/run/hold`), as in ticket 114
- [ ] `web`, `review`, `caps`, `rework-cap` and `flow` pass, each twice with `--rebuild`; report each one's test script time before and after

## Notes

- Sleeps at `74f8fca`: `web.py` 279, 325, 394, 404 (6–8 s; 394 and 404 have no comment: they are "over several sweeps nothing starts" after a cancel); `review.py` 22, 39, 76, 100 (5 s each); `caps.py` 26 and 44 (2 s, in loops of 4 and 3) and 49 (4 s); `rework-cap.py` 20 (7 s); `flow.py` 15 (7 s).
- Baseline test script times alone at 1 vCPU (latest logs before this work): `web` 153 s, `review` 238–244 s, `caps` 118 s, `rework-cap` 239 s, `flow` 123 s.
