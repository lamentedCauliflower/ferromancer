# 67: Deprovision removed Agents

**What to build:** When an Agent is removed from the Nix config, its Gitea account is disabled (login prohibited) and its stored token is revoked and deleted, so it can no longer act. Its history stays in Gitea. Today a removed Agent keeps a working account and token. Found while reviewing ticket 08.

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** done

- [x] After removing an Agent and restarting, its token no longer works and its row is gone
- [x] Its account can't log in or act, but its issues, comments and commits remain attributed to it
- [x] Re-adding the same name reactivates the account with a new token
- [x] Gitea users that were never Ferromancer Agents are never touched

## Notes

- Removed Agents are found only from Ferromancer's own rows: `select agent from agent_tokens where agent <> all($1)` against the config's names. `provision::deprovision` runs on the full pass, before provisioning.
- Each one is acted on only while its Gitea account still carries the marker Ferromancer set when creating it (`<name>@bots.invalid`, the same `ours` test provisioning uses). Such an account leaves every Role team, has every token deleted in Gitea (`revoke_tokens`, now shared with provisioning), gets `prohibit_login: true` through the admin API as Ferro's own token, and its `agent_tokens` and `agents_state` rows are deleted. The account stays, so issues, comments and commits keep their author. A same-named account the Operator made fails the marker test: it is left working, and only our stale row goes.
- Re-adding needs no extra code: provisioning's admin `PATCH` now also sends `prohibit_login: false`, its team membership is restored, and with no stored token a new one is minted and stored. `progress_marks`, `agent_actions` and Conversations are kept as history.
- Live Runs, Claims and Chat Runs: a config change changes `FERRO_CONFIG` and restarts the backend; `supervisor::recover` stops and releases whatever the earlier backend left before provisioning runs, so there are none to end for a removed Agent.
- Tests: the new `deprovision` check (`nix/boot-test/deprovision.py`, with `jq`) leaves an issue and a comment by `dev` and turns `spender` into an ordinary user of that name (as `boot` does for `squat`), then points `FERRO_CONFIG` at the same JSON with those two Agents deleted (a `/run/systemd/system` drop-in) and restarts. It asserts `dev`'s old token answers 401, both rows are gone, `prohibit_login` is true for `dev` (Gitea's database) and false for `spender`, a password login for `dev` does not redirect, `dev`'s issue and comment still name it, it has left `role-implementer`, and `spender`'s password and token still work. Dropping the drop-in and restarting gives `dev` a new token (the old one still 401), lifts the prohibition and puts it back in `role-implementer`. It edits a copy of the rendered config rather than building a second node; that copy still carries the old Config Mirror, which Nix would regenerate in a real config change.
