# 58: Chat Memory editor in the UI

**What to build:** The Operator can view and edit an Agent's Chat Memory in the UI.

**Blocked by:** 38 (Gitea OIDC login, admins only), 57 (Chat Memory file, memory tool and prompt injection)

**Status:** ready-for-agent

- [ ] The editor loads the current memory and saves changes
- [ ] Saved edits appear in the next Chat Run's prompt
- [ ] The size cap is enforced in the editor
- [ ] Each Chat Memory change (the `memory` tool from ticket 57) shows in that Conversation's transcript in the UI, and the editor shows when and in which Conversation memory last changed, so an injected or wrong note can be traced and removed (found reviewing ticket 57: memory text becomes part of every later Chat Run's system prompt)
