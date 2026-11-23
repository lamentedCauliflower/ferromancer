# 02: README becomes a map

**What to build:** Prefactor for tickets 06 and 07. An external agent opening the README sees what a Ferro is and a map of the docs, with one line per branch, worded so it can tell which line is its case. The dev VM material and the testing material move to their own pages, unchanged in substance, and the README keeps no copy of either. The map links only to pages that exist; tickets 06 and 07 add their own lines.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The README holds: the one-paragraph description of a Ferro, the pointer to the glossary, and the docs map. Nothing else.
- [ ] A dev VM page holds everything the README said about running the dev VM, the e2e host check and bringing your own Agents and providers.
- [ ] A testing page holds the testing tiers table and its notes, framed for contributors.
- [ ] The map has one line each for: trying a Ferro locally (dev VM page), looking up an option (the reference, once ticket 01 lands, else omitted), and contributing (testing page). Each line front-loads its trigger.
- [ ] No sentence appears both in the README and in a moved page; links between them are relative and resolve on the forge.
- [ ] Any file the moved text links to (the example config, the boot test list) still resolves from its new location.
