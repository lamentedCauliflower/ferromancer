# 114: Sweep on request for the checks

**What to build:** The VM checks prove that something does *not* happen by sleeping long enough for a few sweeps to go by (`ferro.sleep(7)  # three sweeps go by: ...`). There are about 205 s of these sleeps across the checks, 73 s in `sweep` alone and 31 s in `boot`; they also stretch under load, where a sweep can take longer than the sleep allows (the flake tickets 84, 99 and 100). Give the backend's ctl socket a way to ask for a pass now and to answer once it is over, and give the checks a `sweeps(n)` helper on top of it, which returns after `n` whole passes that started after the call. Convert `boot` and `web`, the two checks that stay in VMs and sleep most. `sweep`, `review`, `rework-cap`, `caps` and `flow` move to the Rust harness (tickets 122–125), so they are not converted. `webhook` keeps its sleeps, because they wait for webhook deliveries, not sweeps. The pass the request runs is the function ticket 122 extracts from the main loop.

**Blocked by:** 122 (Sweep scenarios against a real Gitea, without a VM)

**Status:** ready-for-agent

- [ ] The backend's ctl socket (`/run/ferromancer/ctl.sock`, the one `prelude.py`'s `sock` uses; never the TCP listener nginx publishes) has a request that runs a full periodic pass now (provisioning, protection of every repo, then the sweep: what a due periodic turn of the loop in `src/main.rs` does) and answers only after a pass that *started after the request* has finished; a pass already in flight when the request arrives does not count
- [ ] The answer says whether the pass failed, so a check can never mistake a failed pass for one that went by; a request never hangs while the loop is alive
- [ ] The periodic loop is unchanged otherwise: the same interval (`FERRO_SWEEP_SECS`), a webhook wake-up still runs only the sweep, and two passes never overlap
- [ ] `prelude.py` has `sweeps(n)`, which makes that request `n` times in a row
- [ ] Every sleep in `nix/boot-test/boot.py` and `nix/boot-test/web.py` that stands for sweeps going by is `sweeps(n)` with the same `n` its comment names (no comment: the sleep divided by the 2 s interval, rounded up); any sleep that waits for something else stays, with a comment saying what it waits for
- [ ] Each converted assertion still guards what it guarded: where the comment says a Run is live during those sweeps ("a second Run would have started during the first"), the check makes sure it is (`/run/hold`, which the fake Pi waits on), rather than relying on the fake Pi's own `sleep 3`
- [ ] `webhook.py` keeps its sleeps, with a one-line comment saying why (the periodic pass is 600 s away there), so nobody converts them later
- [ ] `boot` and `web` pass, each twice with `--rebuild`; report each check's test script time before and after (baseline alone, 1 vCPU: `boot` ~146–180 s, `web` 153 s)

## Notes

- Sleeps at `74f8fca`: `web.py` 4 (lines 279, 325, 394, 404: 6–8 s; 394 and 404 have no comment, they are "over several sweeps nothing starts" after a cancel), `boot.py` 5 (lines 101, 153, 194, 209, 276). `boot.py:276` (`ferro.sleep(3)` after a restart, "a start with nothing to change makes no commit") waits for the start's pass, which a `sweeps(1)` after the restart covers.
- The loop: `src/main.rs`, the `tokio::spawn` with `let full = tokio::time::Instant::now() >= due;`. A webhook wake-up (`wake.notified()`) runs only `scheduler::sweep`; the new request must run the full pass, because some of these sleeps prove provisioning changes nothing ("two sweeps go by: nothing is to be made or replaced"). One way: a counter of passes started and one of passes finished (e.g. a `tokio::sync::watch`), and the request waits until `finished > started-at-request`.
- The ctl socket already has a test-facing route of this kind: `/retention` (ticket 36).
- The `webhook` check is not to use this: it sets `FERRO_SWEEP_SECS=600` to prove that webhooks, not the periodic pass, start Runs, and its sleeps mean "a delivery would have happened by now".
- How to measure: `time nix build --rebuild --no-link -L .#checks.x86_64-linux.boot`; the driver prints `(finished: run the VM test script, in N seconds)`.
- Re-planned 2026-11-22: this ticket also takes `web` from the dropped ticket 115. The other checks 115 named move to the harness (122–125).
