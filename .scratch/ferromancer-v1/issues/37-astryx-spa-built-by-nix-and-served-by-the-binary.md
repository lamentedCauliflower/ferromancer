# 37: astryx SPA built by Nix and served by the binary

**What to build:** The web UI is an astryx React single-page app built with Vite into static assets by Nix, with exact version pins. The Rust binary serves it at `/`.

**Blocked by:** 05 (Backend serves / with database migrations)

**Status:** ready-for-agent

- [ ] Visiting `/` from the host loads the SPA shell
- [ ] The frontend builds reproducibly in Nix with no network access at build time
- [ ] astryx packages are pinned to one exact version
- [ ] Client-side routes reload correctly
