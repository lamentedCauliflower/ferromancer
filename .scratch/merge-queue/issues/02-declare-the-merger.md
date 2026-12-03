# 02: Declare the Merger

**What to build:** The Operator names one Agent as the Ferro's Merger. Its Resolutions (ticket 04) settle conflicts at the front of every Merge Queue. Only reviewer approvals fill a queue, so the Merger is required once a reviewer is declared. A Ferro with no Agents, or one still without a reviewer, stays valid, so Agents can still be added one at a time.

Being the Merger is not a Role, and it grants nothing in Gitea. A Resolution pushes to the pull request's branch with the rights of the Merger's Role. Only owners and implementers have those rights, so the Merger must hold one of those Roles.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] `services.ferromancer.merger` names one declared Agent. It is unset by default.
- [x] The build fails in each of these cases, with a message that names the problem and the Agent:
  - a reviewer is declared and `merger` is unset;
  - `merger` names an Agent that is not declared;
  - `merger` names a planner or a reviewer, since neither can push.
- [x] The Config Mirror shows which Agent is the Merger, in `ENVIRONMENT.md` and on that Agent's own page.
- [x] The docs cover the Merger:
  - the options reference is regenerated;
  - `docs/agents.md` says what the Merger does, why it is required once there is a reviewer, and that any Role that pushes may hold it;
  - an example module declares a Merger, and the page quotes it verbatim (the flake check keeps the two in step).
- [x] Every config in the repository that declares a reviewer also declares a Merger, so every check still builds: the examples, the dev VM, the e2e host and the test harness configs.
- [x] Evaluation tests cover each failure case, and show that a Ferro with no Agents, and one with no reviewer and no Merger, both still build.

## Notes

- `merger` option: `services.ferromancer.merger`, `nullOr str`, default null, in `nix/host.nix`, passed to the guest as `ferromancer.merger` (`nix/guest.nix`, for the Config Mirror only). It is not in the backend's JSON config: nothing reads it until ticket 03.
- Build failures: three assertions in `ferroAssertions` (`nix/host.nix`), each naming the option and the Agent: a reviewer is declared and `merger` is null (names the reviewers); `merger` names no declared Agent; `merger` names a planner or a reviewer ("`rev` is a reviewer, which cannot push"). A Ferro with no reviewer, or no Agents, needs none.
- Config Mirror: `ENVIRONMENT.md` has `- Merger: <name>. It resolves ...` or `none`; each `agents/<name>.md` has `- Merger: yes, ...` or `no` (`nix/guest.nix`). Asserted in the `assertions` check (`sample` host: `merger = "loose"`; `has "ENVIRONMENT.md"`, `agents/capped.md`, `agents/loose.md`).
- Docs: `docs/options.md` regenerated with `nix run .#options-doc` (the `options-doc` check passes). `docs/agents.md` has a bullet under Roles (what the Merger does, why required once there is a reviewer, any pushing Role may hold it, the build failures). `nix/examples/agents/roles.nix` declares `merger = "builder"` and `custom-endpoint.nix` `merger = "local-builder"` (it declares a reviewer); `docs/agents.md` re-quotes both, and the `assertions` check's verbatim-quote assert passes.
- Configs with a reviewer: the two examples above, `nix/boot-test.nix` (`ferromancer.merger = "dev"`, a mirror value only: the checks run the guest alone, so the host's rule is not evaluated there), and the flake's own valid-agents case. The dev VM (`dev-vm-example.nix`, `dev-vm-host.nix`), the e2e host and the install guide declare no reviewer, so they needed nothing. `src/testgitea.rs`'s reviewers are JSON for the backend, which has no `merger` field yet (ticket 03), so they are unchanged.
- Tests: `agent-assertions` flake check: "a Ferro with no reviewer needs no Merger" (no Agents; Agents without a reviewer, planner included), "reviewer, no Merger", "undeclared Merger", "planner Merger", "reviewer Merger", and "an owner may be the Merger". Written first: the new assertion turned the existing valid-agents case and the two example modules red before the examples were fixed.
- Checks run: `nix flake check -L --keep-going`: every check green but `web`, which still fails on its known `/api/runs` timing assert (`AssertionError` at line 177 of its script). The Rust tiers were not touched (`cargo-test` check green).
- Not done: nothing in the ticket.
