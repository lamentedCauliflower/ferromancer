# 82: Split the boot test

**What to build:** The single `boot` VM test now takes about 12 minutes (700 s of test script plus VM boot) and grows with every ticket. Every ticket's agent runs it at least once, often several times, so it is the slowest step in the loop. Split it into a few independent NixOS tests that share one guest configuration module and a small Python helper prelude (login, Gitea API helpers, fake-Pi scripts), each starting from a fresh VM. `nix flake check` can then build them in parallel. Found reviewing ticket 81.

**Blocked by:** 81 (Sweep and supervisor edge cases)

**Status:** ready-for-agent

- [ ] The boot test is split into themed checks (e.g. boot and provisioning; Runs, Workspaces and isolation; review and merge flow; web UI and auth; chat), each independent and runnable alone as `.#checks.x86_64-linux.<name>`
- [ ] Every assertion from the old test still exists in exactly one new check (a short mapping in the commit message), and none is weakened
- [ ] Shared setup (Operator login, Gitea helpers, fake-Pi scripts, the test Agents) lives in one place
- [ ] With the checks built in parallel, total wall time is clearly below the old single test's; report both
- [ ] Each new check passes twice with `--rebuild`
