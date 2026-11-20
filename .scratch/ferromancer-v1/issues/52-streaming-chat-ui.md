# 52: Streaming chat UI

**What to build:** The Operator chats with an Agent in the UI using astryx Chat components. Replies stream in with Markdown and tool-call display.

**Blocked by:** 41 (Live Run detail over SSE), 51 (Chatable Agents and first Chat Run over the API)

**Status:** done

- [x] Typing a message streams the reply live
- [x] Tool calls show with their status
- [x] Only chatable Agents are listed for chat

## Notes

- `POST /api/conversations/{id}/messages {text}` now answers 202 `{run}` at once (it no longer waits for or returns the reply). The UI then opens `/api/runs/{run}/events` once per Chat Run (the Run stays up between messages, so later messages arrive on the same stream; the POST no longer holds a request open, so nginx's 60 s read timeout no longer applies to a reply (ticket 53's last criterion; the stream sends a keep-alive comment, but a stream idle past 60 s through nginx was not tested)). Events are the Run page's: `item` `{index, item}` (id = session line) upserted by index, and `end`.
- Partial text: `message_update` `text_delta`s grow one assistant `message` item (each delta is an event carrying the text so far); its `message_end` replaces it with the final text. So `GET /api/runs/{id}` of a finished Run is unchanged.
- The chat page shows every Run's transcript it has seen since it was opened (user messages included, as the stream reports them); earlier history after a reload is ticket 54's. Chatable Agents: `/chat` filters `/api/agents` on `chatable`. Built with astryx `ChatLayout`, `ChatMessageList`, `ChatMessage`, `ChatMessageBubble`, `ChatComposer`, `ChatToolCalls` and `Markdown`; no new dependency.
- Checked by the VM test (curl -N through nginx as the Operator: tool call running then finished, reply growing word by word, a second message on the same stream) and by `vite build`; the rendered page was not looked at in a browser.
