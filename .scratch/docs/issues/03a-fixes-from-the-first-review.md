# 03a: Fixes from the first review

**What to build:** Seven findings from the first review of tickets 01 to 03, fixed. Option descriptions state only what the code does or a ticket records; the Config Mirror text matches the code; a negative `dailyCostCap` is refused with a message instead of an obscure eval error; `nix run .#options-doc` works from anywhere in a checkout.

**Blocked by:** 01, 02, 03

**Status:** done

- [x] 1. Status codes. A chat message over the Agent's own cap is refused with HTTP 429, with 503 only when every Workspace is in use (`src/conversations.rs`). `maxConcurrentRuns` (Agent) said 503 for the own cap; the Agent page line in `nix/guest.nix` said "The rest wait" and `vm.maxConcurrentRuns` said a Run over the cap waits, though a chat message is refused.
- [x] 2. Default rationales. `vm.memory` claimed 2 GiB per Run beside Gitea and Postgres (8192 / 4 leaves nothing, and no per-Run memory limit exists). `vm.vcpu` and `vm.maxConcurrentRuns` claimed a match to each other. Replace with what the repo supports (ticket 66: the spec defaults, 8 GiB leaves room on a 31 GiB host) or the honest trade-off; re-check every other default rationale in `nix/host.nix` and `nix/agent.nix`.
- [x] 3. A negative `dailyCostCap` is refused by a host assertion naming the Agent and the option (it failed `usd` in `nix/guest.nix` with a `lib.head` error). Eval assertion in the `agent-assertions` check, red first.
- [x] 4. The `builtin` skill description says "a skill Ferromancer ships" and lists the valid names, not "its directory in `nix/skills`".
- [x] 5. `enable` states its effect (the backend, web interface and Agents, not only Gitea and Postgres). The stale header comment of `nix/agent.nix` ("Limits and the like are added by the tickets that use them") is removed.
- [x] 6. Prohibitions get a positive target: `description` and `prompt` name where a secret goes (a file under `secretsDir`), `mcpServers` says what the code supports. `operator.username` "must differ from `org`" is checked by a host assertion, with an eval test, red first.
- [x] 7. The `options-doc` app finds the repo root with `git rev-parse --show-toplevel` and fails clearly outside a checkout.

## Notes

- Status codes checked against `src/conversations.rs` (`message`): own cap 429, no free Workspace 503. Task Runs of an Agent over its cap, and any Run over the global cap, wait. Fixed in `nix/agent.nix` (`maxConcurrentRuns`), `nix/guest.nix` (Agent page line) and `nix/host.nix` (`vm.maxConcurrentRuns`).
- Default rationales: the repo records no reason for 4 vCPUs, 4 Runs, 10 USD or 7200 seconds beyond the spec's defaults (ticket 66 for the VM; ticket 32 for 7200), so those descriptions now give the trade-off ("raise it when you raise `vm.maxConcurrentRuns`; no Run has a memory limit of its own") and call the figures starting values. `vm.workspacesSize` keeps its 40 / 4 arithmetic with the missing per-Run limit stated (ticket 87). `vm.nixStoreSize` and `vm.stateSize` lost their invented "holds a few projects" and "suits" claims. Left as is: `chatIdleSeconds` (spec: 15 minutes), `runRetentionDays` (spec: 30 days), `secretsDir` (sops-nix's path), `org`, `port`. Not verifiable here: `thinking` null meaning Pi's `medium`.
- `dailyCostCap` below 0 is a host assertion; red first (`negative cap: expected ... in:` with nothing after it). A cap of 0 and null stay valid (also asserted).
- `operator.username` equal to `org`: added a host assertion (ignoring case, as Gitea does) rather than verify Gitea's refusal against a live instance; asserted in `agent-assertions`, red first.
- MCP: the code hands a Run only `FERRO_API_KEY` and `BRAVE_SEARCH_API_KEY` (`nix/guest.nix`, `ferro-run`), so there is no supported way to give a server a secret of its own; the description says so. For `description` and `prompt`, secrets go in a file under `secretsDir` named by the option that takes one.
- `builtin` names are generated from `nix/skills` with `builtins.readDir`, so `docs/options.md` stays right when ticket 04 adds `ferro` and removes `ferro-placeholder`.
- `options-doc` app: `git rev-parse --show-toplevel`, requires `docs/` there, otherwise exits 1 with a message. Checked from `/tmp` (refused, nothing written) and from the repo root.
- Checks (all pass): `options-doc`, `assertions`, `agent-assertions`, `vm-options`, `runs`. The full suite was not run.
