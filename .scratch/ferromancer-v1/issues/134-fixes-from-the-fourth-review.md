# 134: Fixes from the fourth review

**What to build:** The review of tickets 117, 118 and 131–133 found:
- one criterion ticked but not done
- one assertion dropped
- a wait that passes silently when it sees nothing
- a loop rule stricter than its reason
- a handful of wrong comments and small duplications

Fix them. Found reviewing tickets 117, 118 and 131–133.

**Blocked by:** 118 (Split the nix check), 131 (Main loop fixes from the third review), 132 (Coverage gaps from the third review), 133 (Harness flakes from the third review)

**Status:** ready-for-agent

- [ ] **Whole SSE lines in `chat-questions.py`.** Ticket 132's criterion is not done, though it is ticked. `chat-questions.py:23` still runs `.splitlines()` and `json.loads` on every `data: {` line of `curl -m 3`'s output, including a last line the timeout cut. It parses only whole lines now, by the same rule as `prelude.py`'s `run_events`. The `whole_lines` docstring in `src/testgitea.rs` that names it says what is true.
- [ ] **The GC assertion is back.** Ticket 118 dropped `ferro.fail(f"nix-store --check-validity {out}")  # collected: no Run holds it`, which showed that a finished Run's build leaves no GC root (`git show 094619d:nix/boot-test/nix.py`). It is back in `nix.py`, after that check's final GC.
- [ ] **The second Run's reuse proves something.** In `nix-devenv.py`, the "profile" half of that Run's check holds by construction: `nix-pi.sh`'s `reuse` mode echoes back the path it was given. Make it check something the Run itself finds, or drop that half and keep the registration time, which is the half that tells us anything. Say which in a comment.
- [ ] **Wake-ups gated on `provisioned`.** Today `passed` (`src/main.rs`) mutes wake-ups for as long as protection or the sweep keeps failing. The reason the gate exists is the comments on interrupted Runs (`announce_interrupted`), and those have gone out once `provisioned` is set. So gate `woken` on `provisioned`, and delete `passed`. The loop test shows a wake-up sweeps after a pass whose protection failed.
- [ ] **The mirror wait fails closed.** `pushes_handled` (`src/testgitea.rs`) waits until `"PushUpdates: ferro/config"` is gone from Gitea's process list. If Gitea words or formats that list differently, the wait passes at once without a sound. It asserts that it can read the list (e.g. `?json=true` and its fields), and that it saw the push handler at least once, or saw the handler's write land, before it says the pushes are handled.
- [ ] **The abort-grace bound has room.**
  - `chat-questions.py`'s upper bound on the deaf-Pi wait (`< 45 s`, ticket 117) leaves 10 s for the unit's stop and the Workspace wipe under full-suite load. Raise it to a bound that still catches a grace of 30 s (that would make the wait at least 60 s), e.g. `< 55 s`.
  - Its comment names all three parts: idle timeout, grace, and stop plus wipe.
- [ ] **Comments that are wrong.** In `src/main.rs`:
  - "a pass starts only at the top of a turn": the `/pass` arm starts one too. Passes still never overlap, because one task runs them.
  - "turns the arm off for good": `tokio::select!` disables a non-matching arm for that one `select!` only.

  In `src/testgitea.rs`, `pass_at`'s doc says "late" where `scheduler` says "ahead".
- [ ] **Small clean-ups.**
  - `scheduler::now` only forwards to `memory::now`: call `memory::now` directly and delete it, along with its stale doc.
  - `internal()` uses `send()`.
  - `head_recorded` takes the pull request and branch instead of hard-wiring `pulls/2` and `feat`, or says why with a `ponytail:` comment.
  - `nix-devenv.py` shares `run` and `finished` with `nix.py` through the prelude or a `let` binding, not copies.
  - In `boot.py`, the Operator's token is named so the GLOSSARY's _Avoid_ ("admin") is not used, and one name is used for it throughout.
- [ ] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass, and so do the `boot`, `chat-questions`, `nix` and `nix-devenv` VM checks

## Notes

- From the spec and standards reviews of `094619d..16af85c` (2026-11-23).
- Left as judgement calls, not this ticket:
  - `Loop` and `Ferro` both carry the same five fields.
  - The interrupted-Runs tuple.
  - `flake.nix` listing every check by name.
  - The loop test drives `Loop`'s methods, not `main`'s `select!`. Its body is only `turn()` plus the arms, which the test does cover.
