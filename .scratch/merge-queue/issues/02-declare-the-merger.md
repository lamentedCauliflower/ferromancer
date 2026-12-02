# 02: Declare the Merger

**What to build:** The Operator names one Agent as the Ferro's Merger. Its Resolutions (ticket 04) settle conflicts at the front of every Merge Queue. Only reviewer approvals fill a queue, so the Merger is required once a reviewer is declared. A Ferro with no Agents, or one still without a reviewer, stays valid, so Agents can still be added one at a time.

Being the Merger is not a Role, and it grants nothing in Gitea. A Resolution pushes to the pull request's branch with the rights of the Merger's Role. Only owners and implementers have those rights, so the Merger must hold one of those Roles.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] `services.ferromancer.merger` names one declared Agent. It is unset by default.
- [ ] The build fails in each of these cases, with a message that names the problem and the Agent:
  - a reviewer is declared and `merger` is unset;
  - `merger` names an Agent that is not declared;
  - `merger` names a planner or a reviewer, since neither can push.
- [ ] The Config Mirror shows which Agent is the Merger, in `ENVIRONMENT.md` and on that Agent's own page.
- [ ] The docs cover the Merger:
  - the options reference is regenerated;
  - `docs/agents.md` says what the Merger does, why it is required once there is a reviewer, and that any Role that pushes may hold it;
  - an example module declares a Merger, and the page quotes it verbatim (the flake check keeps the two in step).
- [ ] Every config in the repository that declares a reviewer also declares a Merger, so every check still builds: the examples, the dev VM, the e2e host and the test harness configs.
- [ ] Evaluation tests cover each failure case, and show that a Ferro with no Agents, and one with no reviewer and no Merger, both still build.
