# 29: Every Run leaves a comment

**What to build:** Every Task Run must leave at least one comment on its item. If the Agent didn't, Ferromancer posts a failure comment with the exit reason and a link to the Run.

**Blocked by:** 14 (Sweep starts a Task Run from an assigned issue)

**Status:** done

- [x] A fake-Pi Run that comments gets no extra comment
- [x] A fake-Pi Run that exits silently gets exactly one Ferromancer comment
- [x] A failed or timed-out Run's comment states the exit reason

## Notes

- `scheduler::comment_if_silent`, called in `supervisor::launch` as a Task Run ends: after the `runs` row is final, before `mark_progress` and the Claim release (ticket 86: Gitea changes first, so the mark covers the comment and no sweep sees the item without it). Every end state gets it (`succeeded`, `failed`, `timed_out`); interrupted Runs never reach this path and keep `announce_interrupted`'s comment. Chat Runs have no item.
- "The Agent commented during the Run": a timeline entry of type `comment`, `review` or `code` by the Agent, not one of Ferromancer's own under that account (`agent_words` skips bodies that link to `/runs/`: the Run started, interrupted and silent-Run comments), whose `created_at` is at or after the Run's start. Gitea stamps whole seconds rounded down, so Postgres compares with `date_trunc('second', started_at)` (one guest clock for both; a comment is never earlier than its Run's start, so rounding both down never loses one). A review counts, so a reviewer that only approves is not commented on.
- Posted with the Agent's token, like the Run started comment. As the Operator's user it would be the Operator's change and wake the item; as the Agent it is no change by someone else (`events`), and the progress mark, written after it, records an id past it anyway. A silent Agent therefore gets one Run, one Ferromancer comment and no re-run until someone else changes the item. A failure to comment is logged only.
- Tests: unit `scheduler::tests::agent_words_are_the_agents_own_not_ferromancers`; `sweep` (`quiet`'s Runs and r2's get no extra comment; `silent`'s gets exactly one over several sweeps, from the Agent, one Run); `runs` (the timed-out `timer` Run and a killed Run of `dev` each state `timed_out: run timeout of 20s` / `failed: pi exited before settling`).
