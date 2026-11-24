# 11: Remove the old UI and astryx

**What to build:** The contract step. Every view the Operator uses is the new one (tickets 03–10), so the old views, the astryx design system and its theme are deleted. The bundle carries only the line, the field and the pane. The v1 spec's description of an astryx UI is marked superseded by `.scratch/command-line-ui/spec.md`.

**Blocked by:** 03, 04, 05, 06, 07, 08, 09, 10

**Status:** done

- [x] No old view, the astryx `Theme` wrapper included, is left in the web source, and no code path renders one.
- [x] `@astryxdesign/core` and `@astryxdesign/theme-neutral` are removed from the web package and its lock file. The Nix web build builds without them.
- [x] The browser check has no selector or assertion left that targets the old DOM. It still covers every behaviour in the spec's Testing Decisions.
- [x] The v1 spec's Web UI implementation section says it is superseded by the command-line UI spec and links to it.
- [x] The full suite (`nix flake check`) passes.

## Notes

- By ticket 11 nothing of the old views was left: `web/src/main.jsx` was already only the entry point (the `View` router over the shell) and no `web/src` file mentioned astryx or stylex except `main.css`'s three `@import`s. `@stylexjs/stylex` was an astryx dependency only (no `stylex` plugin in `vite.config.js`, no use in the source), so it went too. Removed from `web/package.json` and `web/package-lock.json` (`npm install`, 0 astryx/stylex entries left).
- `main.css` relied on astryx's `reset.css` (box-sizing, zero margins on headings, `p` and `pre`, lists without bullets, buttons and inputs inheriting the font, links inheriting colour). A 10-line `:where()` block at its top keeps those; with it the browser check still passes unchanged.
- Bundle (`vite build`): CSS 319.94 kB (gzip 50.06) to 9.14 kB (gzip 2.71); JS 422.14 kB (gzip 130.72), unchanged, as the JS never contained astryx (tree-shaken, only its CSS was bundled).
- `nix/web.nix`: `npmDepsHash` is now `sha256-VF1ABrnCAd2CUKs+5o+qtO+OUrGP/gh/yM3D+mk4sng=`; the comment above it said to set the hash to the old hash and now says `lib.fakeHash`. The web package builds without astryx.
- The v1 spec's `**Web UI**` heading now says it is superseded by the command-line UI spec, with a link. Its risks list still has the astryx pin line, left as history. `docs/agents.md` described the Agent page, banner and `unhealthy`; now it names the command line, the note, `broken` and the `agents` list. `docs/options.md` is generated from the Nix options and still says "the Run page" in one option's text; left for a change to that option.
- Browser check: no selector targets the old DOM (no astryx class or attribute appears in `nix/tests/question-card.js`). Every behaviour in the spec's Testing Decisions has assertions there (checked by keyword against the file: did-you-mean, double-Tab list, history across reload, `[y/N]`, hinting, aria-labels, Chat Run redirect, `before` paging, 401 and logout, Markdown with raw HTML). `nix build .#checks.x86_64-linux.question-card` passes ("question card: ok").
- Not met: "The full suite passes". The machine's disk (btrfs, no unallocated space, 6 GB then about 230 MB free) ran out during `nix flake check` and `cargo test`: 571 `ENOSPC` lines, the ferromancer package and the VM checks failed to build, Postgres PANICked on write. Those errors are the disk, not the change (the change touches only `web/`, `nix/web.nix` and docs). I deleted `target/release` and `target/debug/incremental` (rebuildable) to get as far as the web build; `nix-collect-garbage` was refused. Re-run `nix flake check -L --keep-going` and `devenv shell -- cargo test -- --skip testgitea::` after freeing space.
- Criterion 5, closed by ticket 11a (finding 7) once the disk was freed: `nix flake check -L --keep-going` passed ("all checks passed!", no line starting with `error:`) and `devenv shell -- cargo test` passed (75 passed, 0 failed in the main tier).
