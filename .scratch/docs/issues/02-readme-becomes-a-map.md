# 02: README becomes a map

**What to build:** Prefactor for tickets 06 and 07. An external agent opening the README sees what a Ferro is and a map of the docs, with one line per branch, worded so it can tell which line is its case. The dev VM material and the testing material move to their own pages, unchanged in substance, and the README keeps no copy of either. The map links only to pages that exist; tickets 06 and 07 add their own lines.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] The README holds: the one-paragraph description of a Ferro, the pointer to the glossary, and the docs map. Nothing else.
- [x] A dev VM page holds everything the README said about running the dev VM, the e2e host check and bringing your own Agents and providers.
- [x] A testing page holds the testing tiers table and its notes, framed for contributors.
- [x] The map has one line each for: trying a Ferro locally (dev VM page), looking up an option (the reference, once ticket 01 lands, else omitted), and contributing (testing page). Each line front-loads its trigger.
- [x] No sentence appears both in the README and in a moved page; links between them are relative and resolve on the forge.
- [x] Any file the moved text links to (the example config, the boot test list) still resolves from its new location.

## Notes

- The pages are `docs/dev-vm.md` and `docs/testing.md`; the map line for the options reference points at `docs/options.md` (ticket 01 landed).
- The text moved as it was, with three edits: the headings went up a level, the testing page opens with "For contributors changing Ferromancer itself", and the dev VM page says the commands run from a checkout of this repo (the README's context made that implicit). Neither page's old README text remains in the README.
- Two Nix comments named the README (`flake.nix` line 56, `nix/dev-vm-example.nix` line 2); both now name `docs/dev-vm.md`. Nothing else in `flake.nix`, `nix/` or `src/` refers to a README section.
- Verified: the only relative links are `GLOSSARY.md` and `docs/*.md` in the README and `../nix/dev-vm-example.nix`, `../nix/boot-test.nix` in the moved pages, all resolving from `docs/`. A grep of the three files shows no repeated sentence. `nix build .#checks.x86_64-linux.dev-vm-example` and `.assertions` pass after the comment edits.
- Tickets 06 and 07 add their own lines to the map.
