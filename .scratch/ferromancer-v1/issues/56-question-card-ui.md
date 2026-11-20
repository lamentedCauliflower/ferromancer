# 56: Question card UI

**What to build:** Pending `ask_operator` questions render as astryx cards in the chat, as choices, free text or confirmation, and the Operator's answer goes back to the Agent.

**Blocked by:** 52 (Streaming chat UI), 55 (ask_operator extension relayed over RPC)

**Status:** done

- [x] Each question type renders as a card and submits an answer
- [x] An answered card shows the answer and can't be answered twice
- [ ] Manual smoke test: a real owner Agent grills the Operator using cards (steps below)

## Notes

- Each `question` item of a Chat Run's stream renders as an astryx `Card` in the message flow (`QuestionCard` in `web/src/main.jsx`): a `choice` as a `RadioList` plus Answer (submits `{value}`; disabled until one is picked), `text` as a `TextArea` plus Answer (`{value}`), `confirm` as Yes/No buttons (`{confirmed}`), and every card has a Cancel (`{cancelled: true}`). The POST is the same-origin `fetch` the page already uses. There is no chat-specific question component in astryx 0.7.16, so none was used.
- Answered: from the stream's `answer` (the question item is updated in place) or at once after a 204, the card shows `Answer: ...` read-only with no buttons, so it cannot be answered twice. A 409 (answered elsewhere, or the Run is over) shows an "Already answered" banner and disables the card; the stream carries the answer if there is one, so there is no separate refetch.
- Reload: the page does not know the Run after a reload, so it calls `GET /api/conversations/{id}/questions` once on mount and, if a question is pending, opens that Run's stream. The stream replays the Run from its start, questions and their answers included, so the cards come from the replay; the GET only finds the Run (a pending question only exists in the live Run). The rest of the history is ticket 54's.
- Checked by `checks.x86_64-linux.question-card` (`nix/tests/question-card.js`): headless Chromium renders the built SPA at `/chat/1` against a mock API and, through the page, finds the Run from a pending question, shows a stream-answered card read-only, answers a choice (disabled until picked), free text and Cancel with the exact bodies, and gets a 409 on a confirm. The VM test's API-level answer assertions are unchanged.
- Not run: a real Agent asking through the real stack, nor the cards in a human-viewed browser (their look is unchecked).

## Manual smoke test

Not run (needs a real model and a person). To run it:

1. Deploy a Ferro with a chatable `boss` (owner) Agent on a real model, sign in as the Operator and open `/chat`, then start a New Conversation with `boss`.
2. Send: `Ask me three questions with the ask_operator tool, one at a time: which of red or blue I prefer (choice), my name (text), and whether to continue (confirm). Then repeat my answers back.`
3. Each question appears as a card in the chat: pick an option and press Answer; type a name and press Answer; press Yes or No. Each card then shows `Answer: ...` with no buttons, and the Agent's reply repeats the answers.
4. Send `Ask me a choice question`, press Cancel on its card: the card shows `Answer: Cancelled` and the Agent says you did not answer.
5. Send `Ask me my name`, then reload the page before answering: the card is still there and still answerable.
6. In two tabs of the same Conversation, answer one question in the first tab, then press Answer in the second tab before it updates: it shows "Already answered".
