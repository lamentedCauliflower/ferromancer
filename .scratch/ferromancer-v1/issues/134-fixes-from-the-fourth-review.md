# 134: Fixes from the fourth review

**What to build:** The review of tickets 117, 118 and 131–133 found:
- one criterion ticked but not done
- one assertion dropped
- a wait that passes silently when it sees nothing
- a loop rule stricter than its reason
- a handful of wrong comments and small duplications

Fix them. Found reviewing tickets 117, 118 and 131–133.

**Blocked by:** 118 (Split the nix check), 131 (Main loop fixes from the third review), 132 (Coverage gaps from the third review), 133 (Harness flakes from the third review)

**Status:** done

- [x] **Whole SSE lines in `chat-questions.py`.** Ticket 132's criterion is not done, though it is ticked. `chat-questions.py:23` still runs `.splitlines()` and `json.loads` on every `data: {` line of `curl -m 3`'s output, including a last line the timeout cut. It parses only whole lines now, by the same rule as `prelude.py`'s `run_events`. The `whole_lines` docstring in `src/testgitea.rs` that names it says what is true.
- [x] **The GC assertion is back.** Ticket 118 dropped `ferro.fail(f"nix-store --check-validity {out}")  # collected: no Run holds it`, which showed that a finished Run's build leaves no GC root (`git show 094619d:nix/boot-test/nix.py`). It is back in `nix.py`, after that check's final GC. *(Review 2026-11-23: the sample is deterministic, so it repeats the `rooted` check, and it now runs after the restart; ticket 135 fixes it.)*
- [x] **The second Run's reuse proves something.** In `nix-devenv.py`, the "profile" half of that Run's check holds by construction: `nix-pi.sh`'s `reuse` mode echoes back the path it was given. Make it check something the Run itself finds, or drop that half and keep the registration time, which is the half that tells us anything. Say which in a comment.
- [x] **Wake-ups gated on `provisioned`.** Today `passed` (`src/main.rs`) mutes wake-ups for as long as protection or the sweep keeps failing. The reason the gate exists is the comments on interrupted Runs (`announce_interrupted`), and those have gone out once `provisioned` is set. So gate `woken` on `provisioned`, and delete `passed`. The loop test shows a wake-up sweeps after a pass whose protection failed. *(Review 2026-11-23: the test's failing pass comes after good ones, so it passes on the old gate too; ticket 135 fixes it.)*
- [x] **The mirror wait fails closed.** `pushes_handled` (`src/testgitea.rs`) waits until `"PushUpdates: ferro/config"` is gone from Gitea's process list. If Gitea words or formats that list differently, the wait passes at once without a sound. It asserts that it can read the list (e.g. `?json=true` and its fields), and that it saw the push handler at least once, or saw the handler's write land, before it says the pushes are handled.
- [x] **The abort-grace bound has room.**
  - `chat-questions.py`'s upper bound on the deaf-Pi wait (`< 45 s`, ticket 117) leaves 10 s for the unit's stop and the Workspace wipe under full-suite load. Raise it to a bound that still catches a grace of 30 s (that would make the wait at least 60 s), e.g. `< 55 s`.
  - Its comment names all three parts: idle timeout, grace, and stop plus wipe.
- [x] **Comments that are wrong.** In `src/main.rs`:
  - "a pass starts only at the top of a turn": the `/pass` arm starts one too. Passes still never overlap, because one task runs them.
  - "turns the arm off for good": `tokio::select!` disables a non-matching arm for that one `select!` only.

  In `src/testgitea.rs`, `pass_at`'s doc says "late" where `scheduler` says "ahead".
- [x] **Small clean-ups.**
  - `scheduler::now` only forwards to `memory::now`: call `memory::now` directly and delete it, along with its stale doc.
  - `internal()` uses `send()`.
  - `head_recorded` takes the pull request and branch instead of hard-wiring `pulls/2` and `feat`, or says why with a `ponytail:` comment.
  - `nix-devenv.py` shares `run` and `finished` with `nix.py` through the prelude or a `let` binding, not copies.
  - In `boot.py`, the Operator's token is named so the GLOSSARY's _Avoid_ ("admin") is not used, and one name is used for it throughout.
- [x] `devenv shell -- cargo test` and `nix build .#checks.x86_64-linux.cargo-test` pass, and so do the `boot`, `chat-questions`, `nix` and `nix-devenv` VM checks

## Notes

- From the spec and standards reviews of `094619d..16af85c` (2026-11-23).
- **The mirror wait was vacuous, not just fragile**: instrumented, `pushes_handled` read "no push handler running" on the first look in 3/3 runs, because the handler finishes in under a 20 ms poll and its queued write is already in. It now holds the mirror's `repository` row (`select … for update`) while pushing one file through Gitea's contents API: the handler its push queues blocks on that lock, so the list is *seen* to name `PushUpdates: ferro/config` before the wait for its leaving. The list is read as `?flat=true&json=true` JSON (`Processes[].Description`, the shape measured here), and a list that does not read that way fails the test. `probe.txt` is the file that push adds to the mirror, on a `probe` branch of its own (ticket 135) so that the mirror's own pass, which reads only `main`, leaves it be.
  The loop test's protection failure is made with a token of the Operator's that the CLI mints with `read:organization,read:repository,write:repository` (team listing and the mirror still go through) plus an inactive org hook: protection's `strip_hooks` gets the hook listed and cannot delete it (403, no `write:organization`), so the pass returns `Err` with `provisioning == false`; the wake-up after it still sweeps and starts the item's Run.
- `devenv shell -- cargo test`: **46.8 s** wall (70 bin + 2 fake-pi + 6 `pi_rpc` = 78 tests, bin suite 46.31 s). `nix build .#checks.x86_64-linux.cargo-test`: passed, **checkPhase 1 m 06 s**. The loop test is 3.7 s, and the mirror test 2.9–3.3 s over its three instrumented runs.
- VM checks (test script): `boot` **127.95 s**, `chat-questions` **126.38 s**, `nix` **77.69 s**, `nix-devenv` **161.71 s**, all green in one `nix build --max-jobs 6` (3 m 19 s wall); `nix` again with `--rebuild` at 77.69 s. Ticket 118: 80.6 / 153.0 s; ticket 132: `chat-questions` 146.17 s. `nix`'s restored line printed the collected `/nix/store/…-ferro-sample`: the sample's derivation is deterministic, so the Run's build, root's build and `nix-devenv`'s `unheld` are one store path.
- Judgement calls left as they are: `chat-questions`' SSE parse is a `def` rather than a lambda now that it is two steps; the scoped token and org hook for the protection failure live only in the loop test.
- Still left as judgement calls, not this ticket (from the review that found these):
  - `Loop` and `Ferro` both carry the same five fields.
  - The interrupted-Runs tuple.
  - `flake.nix` listing every check by name.
  - The loop test drives `Loop`'s methods, not `main`'s `select!`. Its body is only `turn()` plus the arms, which the test does cover.
