# 05: Backend serves / with database migrations

**What to build:** The Ferromancer Rust binary runs as a service in the VM. It serves a placeholder page at `http://{FerroIP}/` and applies its own database migrations to its Postgres database at startup. Gitea and Postgres do not depend on it.

**Blocked by:** 04 (Serve Gitea at /gitea/ and reach it from the host)

**Status:** ready-for-agent

- [ ] Visiting `/` from the host shows the placeholder
- [ ] The Ferromancer database and its migrations are applied on startup, and re-running is a no-op
- [ ] Stopping or crashing the Ferromancer service leaves Gitea reachable
- [ ] A VM test covers both of the above
