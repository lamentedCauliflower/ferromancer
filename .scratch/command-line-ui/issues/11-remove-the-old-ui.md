# 11: Remove the old UI and astryx

**What to build:** The contract step. Every view the Operator uses is the new one (tickets 03–10), so the old views, the astryx design system and its theme are deleted. The bundle carries only the line, the field and the pane. The v1 spec's description of an astryx UI is marked superseded by `.scratch/command-line-ui/spec.md`.

**Blocked by:** 03, 04, 05, 06, 07, 08, 09, 10

**Status:** ready-for-agent

- [ ] No old view, the astryx `Theme` wrapper included, is left in the web source, and no code path renders one.
- [ ] `@astryxdesign/core` and `@astryxdesign/theme-neutral` are removed from the web package and its lock file. The Nix web build builds without them.
- [ ] The browser check has no selector or assertion left that targets the old DOM. It still covers every behaviour in the spec's Testing Decisions.
- [ ] The v1 spec's Web UI implementation section says it is superseded by the command-line UI spec and links to it.
- [ ] The full suite (`nix flake check`) passes.
