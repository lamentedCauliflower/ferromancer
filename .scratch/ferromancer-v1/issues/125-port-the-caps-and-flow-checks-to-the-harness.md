# 125: Port the caps and flow checks to the harness

**What to build:** Move `nix/boot-test/caps.py` and `nix/boot-test/flow.py` onto the ticket 122 harness, then delete both VM checks:

- `caps` tests the global and per-Agent concurrency caps (ticket 33, read back from the `runs` table's intervals), and an idle Chat Run holding its Agent's cap (ticket 98).
- `flow` drives the whole delivery flow with four Agents playing `nix/boot-test/flow-pi.py`: idea, PRD, two tickets with a blocker, two pull requests reviewed and merged, the PRD closed.

Found benchmarking the test loop (tickets 110–125).

**Blocked by:** 124 (Port the review and rework-cap checks to the harness)

**Status:** ready-for-agent

- [ ] Every scenario of `caps.py` and `flow.py` is a Rust test on the harness, and each assertion keeps its meaning. `caps.py`'s loops that sleep 2 s and assert each time become one pass per iteration.
- [ ] Ticket 98's section needs a Chat Run and the refusal the UI reads from the response body. Port it if the harness can start a Chat Run and call the chat route in-process (the `conversations` router, e.g. via `tower::ServiceExt::oneshot`, without a TCP listener). If not, move that section to the `chat` VM check, and say which in the notes.
- [ ] `flow` runs `flow-pi.py` with the same skill files as now. Python and everything it calls (`gt`, `git`) are on the tests' path, in devenv and in the `cargo-test` check.
- [ ] The `caps` and `flow` checks are gone: their `mk` lines and scripts, and `flowScript` in `nix/boot-test.nix` if nothing else uses it. Fix comments that point at them.
- [ ] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass. Report the new tests' total time, and the warm `cargo test` wall time.
- [ ] `nix flake check` passes. Report its wall time after a one-line `.rs` change (ticket 112's after: 534 s), and how many VM checks are left.

## Notes

- In the full suite (`7f02f36`) `caps` took about 202 s of test script and `flow` 194 s, 115 s of which was one wait for the whole flow to finish.
