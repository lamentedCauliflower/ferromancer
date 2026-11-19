# 56: Question card UI

**What to build:** Pending `ask_operator` questions render as astryx cards in the chat, as choices, free text or confirmation, and the Operator's answer goes back to the Agent.

**Blocked by:** 52 (Streaming chat UI), 55 (ask_operator extension relayed over RPC)

**Status:** ready-for-agent

- [ ] Each question type renders as a card and submits an answer
- [ ] An answered card shows the answer and can't be answered twice
- [ ] Manual smoke test: a real owner Agent grills the Operator using cards
