# 69: Narrow the backend's systemd rights

**What to build:** The backend may manage only its own Run units, and only as pool users. Today a polkit rule lets the backend's user manage any systemd unit, including starting one as root. The backend is reachable from the LAN through nginx, so any flaw in it is root in the VM. Found while reviewing ticket 13.

**Blocked by:** 13 (Run supervisor with Workspace pool)

**Status:** ready-for-agent

- [ ] The backend's user can start, stop and query only `ferro-run-*` units
- [ ] A unit it starts must run as a pool user: an attempt with `User=root`, another system user or no user is refused
- [ ] It cannot stop, restart or modify any other unit (e.g. gitea, postgresql, nginx)
- [ ] A VM test asserts each refusal as the backend's user, and that ticket 13's Run test still passes
- [ ] If polkit can't express the user check, a small root-owned helper that validates the request and calls `systemd-run` is acceptable instead
