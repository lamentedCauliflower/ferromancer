# 59: Manual real-model smoke test of the full flow

**What to build:** Run the whole flow on real models in a real Ferro. The Operator grills an owner in chat, a PRD is filed, the planner files tickets, implementers open pull requests, reviewers merge and the PRD is closed. Record findings.

**Approved (Operator, 2026-11-21):** run the real microVM on the host with a real model (DeepSeek, key at `.secrets/deepseek`, used only as an environment variable, never printed or committed).

**Blocked by:** 16 (Real Pi runs with provider keys), 30 (Full-flow end-to-end VM test), 46 (Ferro base and Role default prompts), 47 (Owner skills), 48 (Planner skill), 49 (Implementer skills), 50 (Reviewer skill), 89 (Package gt and log Runs in)

**Status:** ready-for-agent

- [ ] A small sample project goes from chat to a merged, closed PRD without Operator intervention beyond the chat
- [ ] Each Role stays within its permissions throughout
- [ ] Findings and follow-up issues recorded
- [ ] The real microVM boots with both volumes: `findmnt /state/workspaces` shows `workspaces.img`, not a directory on `state.img`, and a Run's Workspace lands there (ticket 87 verified this only in the NixOS test driver, not in microvm.nix) (found reviewing ticket 87)
- [ ] In the real microVM: the Nix store overlay and database persist across a restart (a path built before is still valid after), a Run fetches from cache.nixos.org and devenv.cachix.org, and `devenv shell` works against GitHub inputs (ticket 21 proved these only offline in the test driver) (found reviewing ticket 21)
