# 53: Idle timeout and resume in a fresh Workspace

**What to build:** A Chat Run ends after 15 minutes without a message, and its Workspace is wiped. The next message starts a new Chat Run in a fresh Workspace that resumes the same Conversation, so the Agent remembers everything said.

**Blocked by:** 51 (Chatable Agents and first Chat Run over the API)

**Status:** ready-for-agent

- [ ] After the idle timeout, the Chat Run's unit is gone and its Workspace is wiped
- [ ] The next message resumes the Conversation with full prior context
- [ ] The idle timeout is configurable
