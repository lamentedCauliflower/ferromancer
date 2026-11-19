# 10: Protect main on new repos

**What to build:** The sweep finds any org repository lacking standard protection on `main` and applies it. Direct push is disabled. The merge and approval whitelists are set to the reviewer team. One approval is required, and admin override is blocked.

**Blocked by:** 09 (Role teams enforce permissions)

**Status:** ready-for-agent

- [ ] A repository created by an owner gets protection within one sweep
- [ ] An implementer cannot push to `main` and cannot merge, even with an approval present
- [ ] A reviewer can merge an approved pull request
- [ ] Already-protected repositories are left untouched
- [ ] A VM test covers all of the above
