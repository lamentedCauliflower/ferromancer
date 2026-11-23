# 04: The `ferro` skill

**What to build:** Every Agent's Runs can load a built-in `ferro` skill that explains how this Ferro works, holding the fixed how-to the base prompt will hand over in ticket 05. It replaces `ferro-placeholder`, is part of every Agent's skills, and no option removes it. Its glossary is the repo's glossary, copied whole at build time. Its body carries only what an agent wouldn't find by looking. Written with the writing-for-agents discipline. See the spec's "`ferro` skill" decisions.

**Blocked by:** 03 (Config Mirror shows the environment and each Agent's limits)

**Status:** ready-for-agent

- [ ] `ferro-placeholder` is gone; nothing references it (the boot check's sample Agent included).
- [ ] The skill is in every Agent's bundle whatever its Role, skills or exclusion options. An eval assertion shows it present for each Role and under every exclusion option there is.
- [ ] The skill's glossary is the repo's glossary file copied at build time. An eval or build assertion fails if the two differ.
- [ ] `gt` recipes, each checked against the packaged `gt`: hand an item over (replace the assignee), Escalate (comment, then assign to the Operator), add and remove a native blocker, and read `ENVIRONMENT.md` and one's own Agent page from the Config Mirror.
- [ ] Workspace facts: `gt` is the Gitea CLI; the Workspace is tmpfs and wiped when the Run ends; no sudo; nix and devenv are present, and how to use them in a Workspace; rootless containers and compose, and how to run them; what the network reaches. Whether the internet is reachable, and through what, is established in this ticket and stated.
- [ ] No generic tool is listed, and nothing restates what one command finds.
- [ ] The description front-loads `ferro` and has one trigger per branch: handing over, Escalating, setting blockers, reading the Config Mirror, an unclear Ferro term, needing what the Workspace has. Start from the spec's draft and refine it against the finished body.
- [ ] Boot check: the existing listing of a Run's skills shows `ferro` and its `SKILL.md` is readable from the Workspace.
