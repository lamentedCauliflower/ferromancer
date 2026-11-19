# 46: Ferro base and Role default prompts

**What to build:** Write the Ferro base prompt and the four Role default prompts. The base covers what a Ferro is, Gitea conventions, single assignee, blockers, how to escalate to the Operator, and the Config Mirror. Each Role default states that Role's job and limits.

**Blocked by:** 15 (Pi bundle builder)

**Status:** ready-for-agent

- [ ] Every Run's system prompt includes the base, its Role default and the Agent's own prompt
- [ ] The prompts use GLOSSARY.md vocabulary
- [ ] Manual smoke test: a real model answers 'how do you escalate?' and 'what may you not do?' correctly per Role
