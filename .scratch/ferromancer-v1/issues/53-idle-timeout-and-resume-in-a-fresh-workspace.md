# 53: Idle timeout and resume in a fresh Workspace

**What to build:** A Chat Run ends after 15 minutes without a message, and its Workspace is wiped. The next message starts a new Chat Run in a fresh Workspace that resumes the same Conversation, so the Agent remembers everything said.

**Blocked by:** 51 (Chatable Agents and first Chat Run over the API)

**Status:** done

- [x] After the idle timeout, the Chat Run's unit is gone and its Workspace is wiped
- [x] The next message resumes the Conversation with full prior context
- [x] The idle timeout is configurable (`services.ferromancer.vm.chatIdleSeconds`, default 900; the VM test sets 30)
- [x] An idle Chat Run doesn't hold a Workspace that a Task Run is waiting for: when the pool is full and Runnable work exists, idle Chat Runs end early (their session resumes on the next message), so chat can't starve Task Runs. Ticket 51 keeps an idle Chat Run alive for a fixed 15 minutes (found reviewing ticket 51)
- [x] Long synchronous replies don't hit nginx's default 60 s `proxy_read_timeout`; streaming (ticket 52) or a longer timeout on the chat path covers it (found reviewing ticket 51)

No nginx change: the message POST returns 202 at once, and the events stream sends a keep-alive every 15 s (axum's default, 4x inside `proxy_read_timeout` 60 s); the VM test sees one on a Run idle for 30 s through nginx.
