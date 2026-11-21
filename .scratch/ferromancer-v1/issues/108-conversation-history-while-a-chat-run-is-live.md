# 108: Conversation history while a Chat Run is live

**What to build:** Ticket 54's `GET /api/conversations/{id}` reads the Pi session file, which belongs to the pool user while a Chat Run is live, so `history` is empty then and the page shows only the live Run's stream: reopening a long Conversation mid-chat shows none of its earlier turns until the Run ends. Found reviewing ticket 54.

**Blocked by:** 54 (Conversation list and history)

**Status:** ready-for-agent

- [ ] While a Chat Run is live, opening its Conversation shows the earlier turns and the live stream, without duplicates (e.g. the backend keeps read access to the session file through a group or ACL, or snapshots it at Run start)
- [ ] A `chat` VM test opens a Conversation mid-Run and sees an earlier turn
