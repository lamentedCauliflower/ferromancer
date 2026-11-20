# 51: Chatable Agents and first Chat Run over the API

**What to build:** Agents with `chat.enable` can be chatted with. The API lets the Operator create a Conversation and post a message, which starts a Chat Run that resumes the Conversation's persistent Pi session. Chat Runs have the Agent's normal tools and Gitea access.

**Blocked by:** 13 (Run supervisor with Workspace pool), 38 (Gitea OIDC login, admins only)

**Status:** done

- [x] Only chatable Agents accept Conversations, and others are refused
- [x] Posting a message returns the Agent's reply, and the session file persists on the state volume
- [x] A second message in the same Chat Run continues the same session
- [x] A Chat Run can act in Gitea as the Agent (e.g. an owner creating a repo)

## Notes

- `POST /api/conversations {agent}` (201 `{id, agent}`; 404 unknown Agent, 422 not `chat.enable`, 409 unhealthy or paused) and `POST /api/conversations/{id}/messages {text}` (200 `{run, reply}`, 503 when no Workspace is free). The reply is the assistant's text of that message; the Run's events stream from `/api/runs/{run}/events` (ticket 52).
- Pi 1.5.2: `--session <path>` opens that file, or creates a session at that path when it does not exist (docs/cli.md, docs/sessions.md; `dist/main.js` `createSessionManager`). A Chat Run drops `--no-session` and passes `--session /conversation/session.jsonl`; the file is `/state/ferromancer/conversations/<id>/session.jsonl`. Not run against the real Pi here, only the fake.
- `ferro-run start <run> <user> <agent> chat <Conversation id> -- ...` binds only that directory (id checked as a number, path built in the helper) at `/conversation`, owned by the pool user for the Run only, and the Workspace home at `/workspace`, because Pi records its cwd in the session file and resumes in it and a later Run may get another pool user.
- A Chat Run stays up between messages (messages to it queue and are prompted one after another) and ends after 15 minutes idle (fixed constant `CHAT_IDLE`; ticket 53 makes it configurable and tests it), or at once when its Pi exits. The next message starts a new Run that resumes the session file.

### Real Pi resume check (2026-11-20, outside the VM)

Pi 1.5.2 with DeepSeek (`deepseek-flash`), two separate `pi --mode rpc --session <file>` processes from different working directories: the first was told a code word, and the second, a fresh process on the same file, answered it correctly. The session file grew from 6 to 8 lines and never contained the provider key.
