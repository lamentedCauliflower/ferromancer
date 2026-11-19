# 01: Spike: isolate a pool user's network with pasta

**What to build:** Prove that a Workspace user can run processes inside its own pasta network namespace in a NixOS guest. The namespace gets a private loopback and keeps outbound internet. Throwaway code: the outcome is a written finding, not production code.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [x] Two pool users, each in its own pasta namespace, both bind the same port (e.g. 5432) at the same time without conflict
- [x] Both namespaces reach the public internet (HTTP fetch succeeds)
- [x] Neither namespace can reach the other's bound port
- [x] Finding recorded in the spec's Further Notes (works / doesn't, and the exact invocation)
