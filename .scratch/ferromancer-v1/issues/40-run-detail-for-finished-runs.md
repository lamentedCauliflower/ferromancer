# 40: Run detail for finished Runs

**What to build:** The Operator opens a finished Run and sees its metadata (Agent, trigger, linked Gitea item, timings, tokens, cost, exit reason) and its full transcript with tool calls.

**Blocked by:** 39 (Run list with filters)

**Status:** done

- [x] The detail view shows all metadata, with a link to the Gitea item
- [x] The transcript renders messages and tool calls from the session file
- [x] An expired transcript shows a clear notice
