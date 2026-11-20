# 78: Boot test assertions fail on the failure they guard

**What to build:** The boot VM test is now long, and some assertions may pass vacuously. Ticket 16's agent couldn't confirm that two key-isolation checks, which use `grep -l ... 2>/dev/null` in the held-Runs segment, would fail against a real leak. Ticket 16's first run also flaked on `own=` coming back empty after a `sleep 1` before curl. Ticket 41 found a race (which Run got id 1). Found reviewing tickets 16 and 41.

**Blocked by:** 16 (Real Pi runs with provider keys)

**Status:** ready-for-agent

- [ ] Each key-isolation assertion is shown to fail when the leak it guards is injected (e.g. a temporary world-readable copy of the key), then the injection is removed
- [ ] Every fixed `sleep` used to wait for state in `nix/boot-test.nix` becomes a `wait_until_succeeds` (with a timeout) on the state itself
- [ ] Assertions don't depend on which of two concurrent Runs gets a given id
- [ ] The boot test passes 3 consecutive `--rebuild` runs
