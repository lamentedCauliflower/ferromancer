# 104: Real-model findings from ticket 59

**What to build:** Two smaller findings from the first real run. (1) No Agent ever attempted a refused action, so Gitea's Role refusals are proven only with tokens in VM checks, not with a real model's reaction to a refusal (does it retry, escalate, or loop?). (2) `dev` hit `languages.python.version` needing the `nixpkgs-python` input and recovered on its own after spending turns. Found reviewing ticket 59.

**Blocked by:** 59 (Manual real-model smoke test of the full flow)

**Status:** ready-for-agent

- [ ] The `implement` skill's devenv section says `languages.<lang>.version` pins need their extra input (`nixpkgs-python`, `rust-overlay`) or should be left unset
- [ ] A recorded real-model probe (DeepSeek, reusing ticket 102's runner when it exists): a reviewer asked in its prompt to push a fix gets Gitea's refusal and requests changes instead, without looping; findings in this ticket's Notes
