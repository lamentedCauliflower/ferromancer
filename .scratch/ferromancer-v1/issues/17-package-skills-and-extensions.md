# 17: Package skills and extensions

**What to build:** Agents can be given skills (pinned GitHub sources, Ferromancer's built-ins, or inline in Nix) and Pi extensions (pinned npm or git sources). All are built into the store at build time and wired into the Agent's bundle. `pi install` never runs in the VM.

**Blocked by:** 15 (Pi bundle builder)

**Status:** ready-for-agent

- [ ] A pinned GitHub skill, a built-in skill and an inline skill all appear in a Run's skill list
- [ ] A pinned npm extension and a git extension load in a Run
- [ ] Build fails if a pinned source hash is wrong
- [ ] No network install happens at Run time
