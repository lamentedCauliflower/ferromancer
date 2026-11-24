# 01: `reportsTo` is checked at build time

**What to build:** An Agent's `reportsTo` that names no declared Agent, or that forms a cycle (including an Agent that reports to itself), fails the build with a clear message, the way other structurally invalid config already does. The web UI's tree of lights (ticket 02) places each Agent under its manager and relies on this: every `reportsTo` resolves and the tree has a root. Today nothing checks it; the option's description says only that it is for display.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] A `reportsTo` naming no declared Agent fails the build, naming the Agent and the missing name.
- [x] A cycle of two or more Agents fails the build, naming the Agents in it.
- [x] An Agent with `reportsTo` set to its own name fails the build.
- [x] A valid tree, and Agents with no `reportsTo`, still evaluate with no failures.
- [x] Covered by the existing Nix failing-assertions checks (a host with extra config, reading the failed assertion messages): one case each for unknown, cycle and self-report, plus the valid tree.
- [x] The `reportsTo` option's description says it must name a declared Agent and must not form a cycle, and `docs/options.md` is regenerated.

## Notes

- The unknown-`reportsTo` assertion already existed (`nix/host.nix`, "there is no Agent named `ghost`", from v1 ticket 08, with a case in `agent-assertions`); it names the Agent and the missing name, so criterion 1 needed no new code. What this ticket added is the cycle check: one more assertion per Agent in `nix/host.nix`, built on a `chain` helper (`builtins.genericClosure` up the managers, each Agent once). An Agent is in a cycle when its manager's chain leads back to it; its message then names the cycle, `agents.a.reportsTo: it closes a cycle: a -> b -> c -> a.`, and a self-report reads `dev -> dev`. Each Agent in the cycle reports; an Agent that only leads into a cycle does not, so the message names the cycle's members only.
- The `reportsTo` option's description (`nix/agent.nix`) now says it must name a declared Agent and form no cycle; `docs/options.md` is regenerated with `nix run .#options-doc`, and `docs/agents.md`'s `reportsTo` bullet says the same in a clause.
- Checks: `agent-assertions` (flake.nix) holds the cases: unknown (existing), a three-Agent cycle with an Agent leading into it, a two-Agent cycle where the leader is not named, a self-report, and a valid tree (owner, lead, two under the lead, a lone Agent) with no failures; the existing valid case covers Agents with no `reportsTo`.
- Ran: red first, `nix build .#checks.x86_64-linux.agent-assertions` failed with `reportsTo cycle: expected 'agents.a.reportsTo: it closes a cycle: a -> b -> c -> a.' in:` and an empty failure list, before the assertion existed. After it, `agent-assertions`, `options-doc` and `assertions` (which evaluates the default, install-guide, example and dev hosts' whole assertions, so none of their `reportsTo` trips the new one) built green. No other tier run: only Nix evaluation changed.
- Not exercised: a VM boot (`boot-test.nix`'s hosts all report to a declared `boss`, and `assertions` evaluates the dev host, not a booted one).
