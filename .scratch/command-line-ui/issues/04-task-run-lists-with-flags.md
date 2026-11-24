# 04: Task Run lists with flags

**What to build:** `runs` takes flags, as in a command-line tool: `runs --agent tomas --state failed`, `runs --repo hyttebok --trigger review`, `runs --item hyttebok#14`. It lists 60 Task Runs a page. When there are more, the list ends with `… older: runs <same flags> --before N`, which can be clicked or typed. Finding every Task Run on one issue works however long ago they ran. This list replaces today's Run list.

**Blocked by:** 02 (the line over the field)

**Status:** ready-for-agent

- [ ] `runs` accepts `--agent`, `--state`, `--repo`, `--trigger`, `--item repo#N` and `--before ID`, in any combination and order. Each list's heading says, in words, what the list is filtered by.
- [ ] Flag values that are wrong give an error line: an unknown flag, a missing value, a state or trigger that does not exist, or an `--item` that is not `repo#N`.
- [ ] `GET /api/runs` gains an `issue` query parameter, which applies together with `repo` and with the `before` cursor. `--item` uses it, so the result is correct beyond the latest 60 Runs.
- [ ] Only Task Runs are listed, never Chat Runs. Each row shows its id, Agent, item, state and duration, and is a link to the Run.
- [ ] The `… older:` line appears only when the API reports more, and opening it shows the next page with the same filters.
- [ ] The URL holds the filters as query parameters on today's route, so a reload or a shared link reopens the same list.
- [ ] Today's Run list view is no longer used.
- [ ] A Rust handler test covers `issue` with `repo`, with `before`, and alongside the existing filters. The browser check covers each flag, the error lines, the heading and paging.
