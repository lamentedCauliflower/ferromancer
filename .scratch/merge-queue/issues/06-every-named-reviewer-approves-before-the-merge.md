# 06: A pull request merges only once every reviewer its ticket names has approved

**What to build:** Before the Merge Queue, the last reviewer merged, and only after checking its first message against the ticket's `## Reviewers` list (ticket 50). A pull request whose requested reviewers fell short of that list was Escalated as malformed. Ticket 01 removed that check along with the merge step. So today, a pull request whose implementer requested only some of the ticket's reviewers joins its Merge Queue, and merges, once those alone approve. Ferromancer merges now, so Ferromancer makes the check. Found reviewing tickets 01–03.

How it works today:
- `runnable::queued` asks for no open review request, no standing request for changes, and a completing approval on the head. It never reads the ticket.
- The ticket is the pull request's `Closes #n`: the `implement` skill writes it, and its Hand-back step (ticket 05) already reads `## Reviewers` from it.
- Ticket 96 weighed reading `## Reviewers` in the sweep, to start reviews, and chose not to: it costs a fetch of the issue per pull request and a parse of `Closes #n`. Here it is needed only for a pull request that would otherwise join a queue, so at most one fetch per such pull request per sweep.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] A pull request whose description names a ticket (`Closes #n`, same repository) with a `## Reviewers` section joins its Merge Queue only when every login in that section has a standing approval: that reviewer's latest undismissed review is an approval. The section is parsed as the `implement` skill parses it (a numbered list of logins). Say in the Notes how the Rust parse and the skill's `sed` are kept in step.
- [ ] A pull request that meets every other entry condition but lacks one of those approvals, with no review request open, is Escalated with a comment naming each missing reviewer. A pull request still under review (a request open) is left alone.
- [ ] A pull request with no `Closes #n`, a ticket with no `## Reviewers` section, or a section that names no one keeps today's rule (an owner's docs pull request, a hand-made one). Say in the Notes whether any of these should be Escalated instead, and why not.
- [ ] A restart loses nothing: everything is read from Gitea each sweep (ADR 0004).
- [ ] Unit tests cover the parse and the entry rule: every named reviewer approved; one missing; a stale approval of one (dismissed, or superseded by its request for changes); no ticket; no section.
- [ ] Scenario tests (the `testgitea::` tier, beside the Merge Queue's):
  - a ticket names `rev` then `rev2`, and its pull request requests only `rev`: once `rev` approves, the pull request is Escalated naming `rev2`, and it is not merged;
  - the same pull request requesting both merges once both approve.
- [ ] Wherever the `review` skill, `docs/agents.md` and the `ferro` skill say when a pull request joins the queue, they say Ferromancer also checks the ticket's reviewers. The `REQUESTS_SETTLE` comment and test in `runnable.rs` say what now catches a request set that falls short.
