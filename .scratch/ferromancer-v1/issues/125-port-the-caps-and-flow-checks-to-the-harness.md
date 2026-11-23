# 125: Port the caps and flow checks to the harness

**What to build:** Move `nix/boot-test/caps.py` and `nix/boot-test/flow.py` onto the ticket 122 harness, then delete both VM checks:

- `caps` tests the global and per-Agent concurrency caps (ticket 33, read back from the `runs` table's intervals), and an idle Chat Run holding its Agent's cap (ticket 98).
- `flow` drives the whole delivery flow with four Agents playing `nix/boot-test/flow-pi.py`: idea, PRD, two tickets with a blocker, two pull requests reviewed and merged, the PRD closed.

Found benchmarking the test loop (tickets 110–125).

**Blocked by:** 124 (Port the review and rework-cap checks to the harness)

**Status:** done

- [x] Every scenario of `caps.py` and `flow.py` is a Rust test on the harness, and each assertion keeps its meaning. `caps.py`'s loops that sleep 2 s and assert each time become one pass per iteration.
- [x] Ticket 98's section needs a Chat Run and the refusal the UI reads from the response body. Port it if the harness can start a Chat Run and call the chat route in-process (the `conversations` router, e.g. via `tower::ServiceExt::oneshot`, without a TCP listener). If not, move that section to the `chat` VM check, and say which in the notes.
- [x] `flow` runs `flow-pi.py` with the same skill files as now. Python and everything it calls (`gt`, `git`) are on the tests' path, in devenv and in the `cargo-test` check.
- [x] The `caps` and `flow` checks are gone: their `mk` lines and scripts, and `flowScript` in `nix/boot-test.nix` if nothing else uses it. Fix comments that point at them.
- [x] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass. Report the new tests' total time, and the warm `cargo test` wall time.
- [x] `nix flake check` passes. Report its wall time after a one-line `.rs` change (ticket 112's after: 534 s), and how many VM checks are left.

## Notes

- In the full suite (`7f02f36`) `caps` took about 202 s of test script and `flow` 194 s, 115 s of which was one wait for the whole flow to finish.

## What the port took

- Three Rust tests on the ticket 122 harness (`src/testgitea.rs`), one per VM section group: `the_global_and_an_agents_own_concurrency_cap_hold` (`caps`'
  global and per-Agent sections), `an_idle_chat_run_yields_its_agents_cap_to_a_task_run` (ticket 98) and `the_whole_delivery_flow_runs_through_gitea` (`flow`).
  Every "about N sweeps" sleep is N calls of `Ferro::pass`; the Runs that must be live while passes go by are held on the harness's own `hold` file, as
  `/run/hold` held them in a VM. The global and per-Agent peaks are read back from the `runs` table's intervals with the check's own SQL.
- Ticket 98's section **stayed on the harness**: the harness can start a Chat Run, and the `conversations` router answers in-process
  (`tower::ServiceExt::oneshot`, no listener), so the test reads the 429 and its body (`solo is at its limit of 1 Runs`) exactly as the UI does. Nothing moved to
  the `chat` VM check. `tower` (feature `util`, already in the lock through axum, so no new crates) joined `[dev-dependencies]`.
- A Chat Run's fake Pi needs its `--session` file: `tests/fake-ferro-run.sh` now maps `/conversation` in the command line to `<run home>/conversation`, where
  the real `ferro-run` binds the Conversation's directory.
- `nix/boot-test/flow-pi.py` is the same script, now harness-only: Gitea's address comes from `GITEA_CLI_HOST` (which `SEED` exports for `gt`) instead of a
  hardcoded `127.0.0.1:3000`, and the `clone_url` assertion names that same root. Python 3 joined devenv's `packages` and the `cargo-test` check's
  `nativeCheckInputs`; that check's source gained `flow-pi.py` and the to-spec/to-tickets skills, since its Run works their command blocks.
- One assertion needed the whole-second stamp: under the suite's load the first PRD Run started in the same second ticket 3 was created, so it now asserts the
  ticket was created while that Run was live (`date_trunc('second', started_at) <= created_at and ended_at >= created_at`) rather than strictly
  `started_at < created_at`.
- The `caps` and `flow` `mk` lines and scripts are gone, with `flowScript` in `nix/boot-test.nix`; `task-run.sh`'s `ferro/queue*` early exit went with `caps`,
  and `flake.nix`'s list of checks is corrected. 11 VM checks are left.

## Times

- New tests, each alone: the caps **7.2 s**, ticket 98's chat section **3.1 s**, the delivery flow **39.3 s** (about 22 s of it the two review Runs: the two
  5 s `REQUESTS_SETTLE` waits and `gt` re-checking mergeability). Against `caps`'s ~202 s and `flow`'s ~194 s of VM test script.
- Warm `devenv shell -- cargo test`: **38.1 / 39.1 s before** (ticket 124) → **56 s and 54 s after**, 68 tests in the bin suite (54.2 and 53.3 s of it; the flow
  test is what the suite now waits for, ~50 s under its parallel load).
- `nix build .#checks.x86_64-linux.cargo-test`: checkPhase **1 m 12 s**, 68 + 6 + 2 tests green, a no-op on the second invocation.
- `nix flake check -L --keep-going` after a one-line `.rs` change in a scratch worktree (`/tmp/ferro-bench-125`, removed after): **all checks passed**, exit 0,
  **472 s** (7 m 52 s), no `error:` at the nix level (the log's `error:` lines are Gitea's and the checks' own, inside the VMs). Ticket 112's after: 534 s.
  Script times: `nix` 354 s, `runs` 304 s, `web` 188 s, `containers` 187 s, `boot` 180 s, `chat-questions` 176 s, `webhook` 129 s, `chat` 128 s, `workspaces`
  98 s, `recovery` 91 s, `deprovision` 60 s.
