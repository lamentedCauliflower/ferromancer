# 29: Every Run leaves a comment

**What to build:** Every Task Run must leave at least one comment on its item. If the Agent didn't, Ferromancer posts a failure comment with the exit reason and a link to the Run.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** ready-for-agent

- [ ] A fake-Pi Run that comments gets no extra comment
- [ ] A fake-Pi Run that exits silently gets exactly one Ferromancer comment
- [ ] A failed or timed-out Run's comment states the exit reason
