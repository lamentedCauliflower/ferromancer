# 10: Protect main on new repos

**What to build:** The sweep finds any org repository lacking standard protection on `main` and applies it. Direct push is disabled. The merge and approval whitelists are set to the reviewer team. One approval is required, and admin override is blocked.

**Blocked by:** 09 (Role teams enforce permissions)

**Status:** done

- [x] A repository created by an owner gets protection within one sweep
- [x] An implementer cannot push to `main` and cannot merge, even with an approval present
- [x] A reviewer can merge an approved pull request
- [x] ~~Already-protected repositories are left untouched~~ Superseded by ticket 68: this let a repo admin weaken a rule permanently. The sweep must reset every rule to the standard instead
- [x] A VM test covers all of the above
