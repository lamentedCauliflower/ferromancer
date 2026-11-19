# 06: Create the Operator account and org at bootstrap

**What to build:** On every Ferro start, an idempotent bootstrap ensures the Operator's Gitea admin account (username, email, password from a file) and the Ferro org (configurable name, default `ferro`) exist.

**Blocked by:** 03 (Boot a microVM with Postgres and Gitea)

**Status:** done

- [x] The Operator can log in to Gitea with the password from the configured file
- [x] The org exists with the configured name
- [x] Running the bootstrap twice changes nothing and does not error
- [x] Regular org creation is disabled for non-admins
- [x] A VM test asserts the account and org after two boots
