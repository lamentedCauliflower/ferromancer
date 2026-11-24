# 08: Home note, open questions, Escalations and the ticker

**What to build:** `home` (and opening the Ferro) says in sentences who is working on what and for how long, then what needs the Operator: every open `ask_operator` question across all Conversations, paused Agents with when they resume and the command that unpauses them, and unhealthy Agents with the reason. When nothing does, it says "Nothing needs you."
- A light whose Agent needs the Operator says "asks you", "paused" or "broken" under it.
- The "you" light shows the Escalation counts, each linking to the Operator's assigned issues or pull requests in Gitea.
- A ticker of the last few finished Task Runs runs along the bottom.

These replace today's header and home page.

**Blocked by:** 02 (the line over the field)

**Status:** ready-for-agent

- [ ] New `GET /api/questions`: every unanswered `ask_operator` question across all Conversations, each with its Conversation id and Agent, newest first. It is polled with the rest every 5 seconds. The per-Conversation questions endpoint stays.
- [ ] The home note:
  - Each live Run is one sentence: the Agent, what it is on (a Task Run's item, or "talking with you" for a Chat Run, linking to the Conversation) and how long.
  - Each open question links to its Conversation.
  - Each paused Agent shows when it resumes and `agent unpause <name>`.
  - Each unhealthy Agent shows the reason.
  - Otherwise it says "Nothing needs you."
- [ ] A light's need label is "broken", "paused" or "asks you", in that order of precedence. The label is part of the light's accessible name.
- [ ] The "you" light shows the issue and pull request Escalation counts when any are open, each a link to the Operator's assigned view in Gitea.
- [ ] The ticker shows the last 6 finished Task Runs (never Chat Runs), each a link coloured by state.
- [ ] Today's header and home page are no longer used.
- [ ] A Rust handler test covers `GET /api/questions` across more than four Conversations, leaving out answered questions. The browser check covers each kind of home sentence, "Nothing needs you.", the need labels and the Escalation links (moving the existing header check), and the ticker.
