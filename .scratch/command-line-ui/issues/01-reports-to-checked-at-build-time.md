# 01: `reportsTo` is checked at build time

**What to build:** An Agent's `reportsTo` that names no declared Agent, or that forms a cycle (including an Agent that reports to itself), fails the build with a clear message, the way other structurally invalid config already does. The web UI's tree of lights (ticket 02) places each Agent under its manager and relies on this: every `reportsTo` resolves and the tree has a root. Today nothing checks it; the option's description says only that it is for display.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] A `reportsTo` naming no declared Agent fails the build, naming the Agent and the missing name.
- [ ] A cycle of two or more Agents fails the build, naming the Agents in it.
- [ ] An Agent with `reportsTo` set to its own name fails the build.
- [ ] A valid tree, and Agents with no `reportsTo`, still evaluate with no failures.
- [ ] Covered by the existing Nix failing-assertions checks (a host with extra config, reading the failed assertion messages): one case each for unknown, cycle and self-report, plus the valid tree.
- [ ] The `reportsTo` option's description says it must name a declared Agent and must not form a cycle, and `docs/options.md` is regenerated.
