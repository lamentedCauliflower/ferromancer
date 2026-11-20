# 82: Split the boot test

**What to build:** The single `boot` VM test now takes about 12 minutes (700 s of test script plus VM boot) and grows with every ticket. Every ticket's agent runs it at least once, often several times, so it is the slowest step in the loop. Split it into a few independent NixOS tests that share one guest configuration module and a small Python helper prelude (login, Gitea API helpers, fake-Pi scripts), each starting from a fresh VM. `nix flake check` can then build them in parallel. Found reviewing ticket 81.

**Blocked by:** 81 (Sweep and supervisor edge cases)

**Status:** done

- [x] The boot test is split into themed checks (e.g. boot and provisioning; Runs, Workspaces and isolation; review and merge flow; web UI and auth; chat), each independent and runnable alone as `.#checks.x86_64-linux.<name>`
- [x] Every assertion from the old test still exists in exactly one new check (a short mapping in the commit message), and none is weakened
- [x] Shared setup (Operator login, Gitea helpers, fake-Pi scripts, the test Agents) lives in one place
- [x] With the checks built in parallel, total wall time is clearly below the old single test's; report both
- [x] Each new check passes twice with `--rebuild`

**Done:** `nix/boot-test.nix` now returns six checks, each a fresh VM with the same `ferro` node and Agents and the shared prelude `nix/boot-test/prelude.py` (Operator login, Gitea and database helpers, Run and chat helpers, `up()`, `unhealthy_ghoul()`), plus one script per check in `nix/boot-test/<name>.py`:

- `boot`: boot, Gitea and Postgres, provisioning, Roles, branch protection, secrets, the sub-path, state across a reboot.
- `runs`: the Run supervisor, Workspaces, isolation, network, provider keys, the backend's systemd rights (the only check with the `outside` and `fakehost` nodes).
- `sweep`: the sweep, claims, review, rework, merge, parking, an unreadable repo.
- `web`: OAuth bootstrap, sessions, the Run list and detail, live SSE, the cost cap, the Agent page.
- `chat`: Conversations, streaming, the idle timeout.
- `chat-questions`: `ask_operator`, a Pi that ignores the abort, Chat Runs not starving Task Runs.

Wall time: the old single test took 706 s (704.6 s of test script); the six built together (`nix build --no-link -L --max-jobs 6 .#checks.x86_64-linux.{boot,runs,sweep,web,chat,chat-questions}`) took 231 s, the slowest being `runs` at 219 s of script. Each passes twice (`--rebuild`).
