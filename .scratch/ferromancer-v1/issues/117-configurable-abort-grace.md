# 117: Configurable abort grace

**What to build:** When a Chat Run goes idle, the supervisor asks Pi to abort and gives it `ABORT_GRACE`, a hard-coded 30 s (`src/supervisor.rs`), before it kills a Pi that ignores the abort. `chat-questions` proves that with a Pi that ignores it, and so waits 30 s of idle timeout plus 30 s of grace (its longest wait: 59–61 s for `failed:abort timed out`). Make the grace a setting with the same 30 s default, as `FERRO_SWEEP_SECS` is for the sweep interval, and give the checks a short one, so `chat-questions` stops waiting on a constant chosen for real Pis.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] The abort grace is read from the backend's environment (e.g. `FERRO_ABORT_GRACE_SECS`), defaulting to 30 s when unset or unparsable; every use of `ABORT_GRACE` uses it; a real Ferro, which does not set it, behaves exactly as before
- [x] The VM checks' `ferro` node sets it to a few seconds (next to `FERRO_SWEEP_SECS` in `nix/boot-test.nix`)
- [x] Every timing assertion in `chat-questions.py` and `chat.py` that depends on the grace (bounds such as `early(busy_run, 37)`) is re-derived from the new value, with a comment that names both the idle timeout and the grace; none is merely loosened
- [x] `chat` and `chat-questions` pass, each twice with `--rebuild`; report `chat-questions`'s test script time before and after (baseline alone ~165–181 s at 1 vCPU)

## Notes

- `ABORT_GRACE` const is gone: `Supervisor::abort_grace`, read once in `Supervisor::new` from `FERRO_ABORT_GRACE_SECS` (`.parse().ok().unwrap_or(30)`, the pattern `FERRO_SWEEP_SECS` uses); the abort deadline uses it. A real Ferro sets nothing, so 30 s as before.
- `nix/boot-test.nix` sets `FERRO_ABORT_GRACE_SECS = "5"` beside `FERRO_SWEEP_SECS = "2"`. Checked by evaluating the checks' nodes: `chat`/`chat-questions`/`recovery` get 5, and `webhook` still `mkForce`s only `FERRO_SWEEP_SECS` (600) — its grace is 5 too.
- Bounds re-derived for 30 s idle + 5 s grace: `chat-questions`'s `failed:abort timed out` wait asserts `>= 35 s and < 45 s` (was `>= 60 s`; a 30 s grace would end it at 60, so the upper bound keeps the setting tested). `early(busy_run, 37)` is unchanged and its comment now says why the grace is not in it: its end is the reclaim (a sweep after its 15 s turn) or, if that were missed, the 30 s idle timeout — an abort grace only ever goes to a Pi that ignores an abort. `chat.py` has no grace-dependent bound (`>= 30 s` is the idle timeout alone, and its Pi settles at once).
- `chat-questions` test script: 125.28 s, 125.87 s, 122.61 s after (3 runs, two with `--rebuild`); baseline ~165–181 s alone at 1 vCPU, and the old single wait was 59.44 s. `chat`: 92.42 s, 86.14 s, 86.71 s. `recovery`: 53.12 s (untouched, run once). The three-check build passed, then `chat`+`chat-questions` twice more with `--rebuild`.
- `devenv shell -- cargo test -q` and `nix flake check --no-build` pass.

## Notes

- `src/supervisor.rs:91` `const ABORT_GRACE`, used at line 401 when an idle Chat Run is abandoned. `chatIdleSeconds = 30` in `nix/boot-test.nix` stays: its comment says the chat sections need that long to finish a turn and send the next message.
- Baseline log 2026-11-22: `(finished: waiting for success: ... grep -qx 'failed:abort timed out', in 59.44 seconds)`.
