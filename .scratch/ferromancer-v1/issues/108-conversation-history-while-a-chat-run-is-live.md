# 108: Conversation history while a Chat Run is live

**What to build:** Ticket 54's `GET /api/conversations/{id}` reads the Pi session file, which belongs to the pool user while a Chat Run is live, so `history` is empty then and the page shows only the live Run's stream: reopening a long Conversation mid-chat shows none of its earlier turns until the Run ends. Found reviewing ticket 54.

**Blocked by:** 54 (Conversation list and history)

**Status:** done

- [x] While a Chat Run is live, opening its Conversation shows the earlier turns and the live stream, without duplicates (e.g. the backend keeps read access to the session file through a group or ACL, or snapshots it at Run start)
- [x] A `chat` VM test opens a Conversation mid-Run and sees an earlier turn

## Notes

- Snapshot, not permissions: `ferro-run` gives the Conversation's directory to the pool user for the Run and Pi creates `session.jsonl` 0600 under that uid (a `SEED` umask of 077), so a shared group or an inherited ACL would grant nothing. Instead `Supervisor::chat`, under the chats lock and before the Run is launched, copies the session file to `<conversations>/<id>.history.jsonl` — beside the Conversation's directory, which is never bound into the Units, so it stays the backend's (`supervisor::history_path`). An unreadable source copies nothing, i.e. an empty history.
- `GET /api/conversations/{id}` reads that copy while a Run is live and the session file otherwise, so the history stops exactly where the live stream begins and no turn is in both. The UI needed no change: it already renders the history, then the Run's transcript, and its ponytail note about a replay on top of the history is now a plain statement.
- `chat` check: continuing the Conversation whose Run has just been stopped starts a new Run, and opened mid-Run it now reports that Run *and* the earlier turn from the copy; a new Conversation's first Run still has an empty history (nothing came before it).
- The copy is overwritten at every Run start, so at most one per Conversation; retention does not cover it, like the session files it comes from.
