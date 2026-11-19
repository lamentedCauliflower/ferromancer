# 49: Implementer skills

**What to build:** Ferromancer's implement and tdd skills for implementers. The implementer works test-first, pushes a feature branch, opens a pull request with `Closes #n`, assigns itself, requests the reviewers named on the ticket in order, and handles Rework by pushing to the same branch.

**Blocked by:** 17 (Package skills and extensions)

**Status:** ready-for-agent

- [ ] Pull requests always contain `Closes #n` and are self-assigned
- [ ] Reviewers are requested in the order the ticket names them
- [ ] On Rework, the skill reads the latest review and pushes fixes to the same branch
- [ ] The skill uses devenv by default to set up the environment
