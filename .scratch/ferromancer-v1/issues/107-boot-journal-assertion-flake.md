# 107: Boot journal assertion flake

**What to build:** `nix/boot-test/boot.py` asserts `journalctl -u ferromancer | grep -q 'ferro/config'` finds nothing, meaning the sweep reads the Config Mirror without a skip line. But a transient, retried line ("protecting new ferro/config failed … 403", from the repo-created webhook racing protection) also matches, so `boot` failed once during ticket 45 and passed on rerun. Found reviewing ticket 45.

**Blocked by:** 45 (Escalation count linking to Gitea)

**Status:** done

- [x] The assertion matches only the sweep's skip line it means to exclude, not any line naming the repo
- [x] Whether the transient 403 while protecting the new Config Mirror is itself a bug (it retries and succeeds) is decided and recorded in this ticket
- [x] `boot` passes 5 times in a row under ticket 84's load

## Notes

- Assertion: it is now `grep -qF 'reading ferro/config failed, skipping it this sweep'`, the line `scheduler::snapshot` prints when a repo cannot be read. `boot` only means to exclude that one; the old `grep 'ferro/config'` matched any line naming the repo, which is how the 403 line failed `boot` during ticket 45.
- Reproduced at once, on the first plain build of `boot` with no load at all, and it is the same race ticket 45 saw. The start's `provision::mirror` and the repo-created delivery (`hooks::deliver` → `protect_one`) protect the new `ferro/config` at the same time. Both read no tag or branch rule and both create it; Gitea answers the loser 403 "Tag protection already exist" (`routers/api/v1/repo/tag.go`) or "Branch protection already exist" (`routers/api/v1/repo/branch.go`), sometimes 500 on the branch rule (a duplicate insert). The failing build's log: `POST .../tag_protections` 201 on one connection and 403 on the other, then `provisioning failed, retrying: HTTP status client error (403 Forbidden) for url .../repos/ferro/config/tag_protections`. Which pass loses decides the line: `protecting new ferro/config failed, the sweep will retry: ... 403` (the ticket's, the webhook's pass) or `provisioning failed, retrying` (the start's mirror).
- Decision: a real bug in provisioning, not noise. The rule does exist after the loser's error, but the losing pass is abandoned: when it is the start's `mirror()`, the Config Mirror's content is written only by the 5 s retry (so a fresh Ferro can come up with an empty mirror), and when it is a delivery, the repo's remaining rules wait for the next sweep, up to a minute.
- Fix: `protect_repo` takes a process-wide `tokio::sync::Mutex`, so the three callers (a start's mirror, a repo-created delivery, the sweep's pass) never create the same rule at once. ponytail: one lock for every repo; protection is a handful of requests per sweep.
- Replay (thrown away, not committed): delete `ferro/config` and restart `ferromancer` 8 times. Before the fix 7 of 8 recreations logged a protection error; after it 0 of 8 (only the pre-existing "Gitea is not up yet" `teams` retry, which the next attempt in the same start absorbs).
- Checks: `cargo test` (2 + 47 + 6 pass), `nix flake check --no-build`, `boot`, `runs` and `sweep` built (all pass); then `boot` rebuilt 5 times with 32 busy-loop processes on the 16-core host, 5 of 5 passed (about 200 s each), and none of the five journals holds a protection error.
