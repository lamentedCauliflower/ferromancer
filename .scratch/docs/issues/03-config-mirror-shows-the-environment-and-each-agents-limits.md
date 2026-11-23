# 03: Config Mirror shows the environment and each Agent's limits

**What to build:** An Agent in a Run can read, from the Config Mirror, the values that vary per Ferro and its own limits. A new `ENVIRONMENT.md` holds the Ferro-wide values. Each Agent's page gains its limits, so a Planner can also see which Agent can afford a heavy ticket. All of it is generated from the Ferro's Nix config, regenerated on every pass like the rest of the mirror, and holds no key, key file path or token. See the spec's "Config Mirror additions".

**Blocked by:** None (can start immediately)

**Status:** done

- [x] `ENVIRONMENT.md` shows the Gitea root URL, the org, the global concurrent-Run cap, the chat idle time, the transcript retention days, and the state, Workspaces and Nix store volume sizes, each with one line on what it means for a Run.
- [x] Each Agent page additionally shows: model, thinking level (or Pi's default), daily cost cap (or none), Run timeout, per-Agent concurrency cap (or none: only the global cap), and whether it is chatable.
- [x] `AGENTS.md` links to `ENVIRONMENT.md`.
- [x] Eval assertions (the existing assertion check) on a sample config: `ENVIRONMENT.md` shows the configured values; an Agent page shows its configured limits and the "none" forms for null ones.
- [x] Eval assertion: no mirror file contains any provider key file path, the Operator password file path, the web search key file path, or the secrets directory.
- [x] Boot check: one assertion that a Run reads `ENVIRONMENT.md` from the mirror from inside its Workspace (through Gitea, as a Run would), extending the existing check that reads the mirror or lists a Run's skills.
- [x] The scenario tier stays green unchanged (the new files ride the existing regeneration and repair path).

## Notes

- `nix/guest.nix` (`mirrorFiles`): `ENVIRONMENT.md` is new, each Agent page gains Model, Thinking, Daily cost cap, Run timeout, Concurrency and Chat lines, and `AGENTS.md` links to `ENVIRONMENT.md`. Each value carries one line of what it means for the Run (consequences, not scheduler internals). The null forms read "Pi's default", "none" and "none of its own, only the global cap of N Runs". Floats print without Nix's trailing zeros (`usd`: 2.5, not 2.500000). `src/provision.rs` needed no change: the mirror is a path-to-text map.
- Volume sizes exist only on the host, so the guest got three options (`stateSize`, `workspacesSize`, `nixStoreSize`, same defaults as the host's) that `nix/host.nix` passes through beside `chatIdleSeconds`. The guest also got an internal read-only `ferromancer.mirror`, so the flake's checks can read the files without building the JSON; `configFile` uses it. The options reference is unchanged (host options only), so no regeneration.
- Eval assertions are in the existing `assertions` check (`flake.nix`, `mirrorChecks`), on a host with every value off its default and two Agents (all limits set; `dailyCostCap = null` with the rest default). They also assert that no mirror file holds the secrets dir, the guest secrets dir, or the Operator password, provider key or web search key path (host and guest forms).
- Red then green, one slice at a time: missing `mirror` attribute, then the missing `ENVIRONMENT.md` values; Agent page lines (`lacks '- Model: ...'`, then `2.500000`); the secret-path check (a temporary leak of the web search key path failed it); the `AGENTS.md` link (temporarily removed, failed).
- Boot check: `runs` already has the one Run that is a Task Run with a token (`ferro/gtr`, the `gt` check), so the assertion is there: that Run reads `ENVIRONMENT.md` with `gt api` from inside its Workspace, and `runs.py` asserts two of its lines (`- Org: ferro.`, `- Concurrent Runs: 2.`). The `ls skills` step of the other Runs could not carry it: Runs started through the socket have no Gitea token or address. Red first (`KeyError: 'environment'`), then green. The line is in `nix/boot-test/task-run.sh`, which the Rust harness also plays; its `gtr` branch is not played there.
- Checks run (all pass): `nix build .#checks.x86_64-linux.assertions` (about 4 s per eval; 4 s green); `nix build .#checks.x86_64-linux.runs` (4 min 27 s wall, which includes rebuilding the guest after the mirror text changed); scenario tier `devenv shell -- cargo test testgitea::` (22 passed, 0 failed, 51 s); `options-doc`, `agent-assertions`, `vm-options` (pass).
