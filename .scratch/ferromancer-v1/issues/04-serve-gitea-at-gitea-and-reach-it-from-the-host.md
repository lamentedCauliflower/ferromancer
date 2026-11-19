# 04: Serve Gitea at /gitea/ and reach it from the host

**What to build:** Gitea is reachable from the host's LAN at `http://{FerroIP}/gitea/`, through an in-VM reverse proxy and a qemu port forward, without changing the host's network config (ADR 0003).

**Blocked by:** 03 (Boot a microVM with Postgres and Gitea)

**Status:** done

- [x] Gitea's web UI loads at `/gitea/` from the host, with working assets and links
- [x] `ROOT_URL` is pinned and URL detection from the Host header is disabled
- [x] Escaped paths (e.g. `%2F` in branch names) survive the proxy
- [x] A VM test clones, pushes and fetches a repository over HTTP through the sub-path
