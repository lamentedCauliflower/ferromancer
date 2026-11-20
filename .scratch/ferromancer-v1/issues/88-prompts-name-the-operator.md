# 88: Prompts name the Operator

**What to build:** Ticket 46's base prompt tells Agents to Escalate by assigning the item to the Operator, and identifies the Operator only as "the Gitea account that owns the organisation". An Agent can't reliably find that: org owner teams are hidden from non-owners, and guessing wrong means an Escalation assigned to a random account or not at all. Ferro knows the Operator's username (`ferromancer.operator.username`), so put it in the prompt, e.g. by substituting it into `base.md` when the bundle is built, or by a line Ferro appends at Run start. Found reviewing ticket 46.

**Blocked by:** 46 (Ferro base and Role default prompts)

**Status:** ready-for-agent

- [ ] Every Run's system prompt names the Operator's Gitea username exactly
- [ ] The `pi-bundle` check (or a VM assertion) shows the configured username, not a placeholder, in a built bundle
- [ ] Changing the Operator's username in config changes the prompt with no other edit
