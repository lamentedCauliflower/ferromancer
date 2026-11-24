# 12: The prototype's look, scaled to the screen

**What to build:** The UI looks like the prototype's variant F that the Operator picked, and fills the screen at every size. Today it works as specified but looks worse. Seen side by side on the same mock data at 1440×900 and 2560×1440:
- The tree and the note hang off the top edge, and most of a large screen is empty.
- The note and the lists are small monospace in teal and blue.
- The field is flat, with no gradient and no glow.
- The Conversation and Task Run panes are full-height slabs flush to the right edge.
- The prompt is bare, with no hint of what the line takes.

Tickets 02–08 rewrote the prototype's CSS instead of porting it. Port it faithfully, then make what neither version handles scale with the viewport.

The prototype's styles are in commit `657bb36` (its branch is deleted; the commit is still in the clone at `~/Documents/Projects/proto/ferromancer`, checked out there detached): `web/src/prototype/field.css`, `linefield.css` and `pichat.css`, plus the markup in `VariantLineField.jsx`, `VariantField.jsx` and `PiChat.jsx`.

**Blocked by:** 11a (fixes from the final review)

**Status:** done

- [x] **Layout.** Positions follow the prototype:
  - the tree sits in the lower middle of the field, on the left;
  - the note sits on the right, centred against the tree;
  - the ticker sits along the bottom.

  All of them are placed in viewport units, as F does. The tree still stays in the same place on every view.
- [x] **Type.** The note, the lists and the pane's prose use F's proportional font and its `clamp()` sizes. Links are underlined, and the colours are F's: bone for text, clay for what needs the Operator. Monospace stays for the line, commands, `kbd`, tool calls and the Chat Memory editor. Section headings are F's quiet, small, letter-spaced labels.
- [x] **The field.** F's gradient and vignette are back, and so are the lights' glow and halo.
- [x] **The line.**
  - The prompt has F's size and its place under a thin top bar showing `ferro` and the UTC clock.
  - The top bar also carries a `sign out` link that does what `logout` does.
  - An empty line shows a ghost placeholder of example commands in the new grammar, for example `runs --state failed   agent maren   chat maren`.
  - A hint row under the line reads `/ to type · Tab completes · ↑↓ history · help lists what it takes`.
  - The prompt text itself stays `ferro:<path>$` (spec), not F's `ferro/`.
- [x] **Lists.** The runs list, the Agent note's Task Runs and Conversations, `agents` and `chats` use F's compact rows (dim, aligned, coloured by state) and F's `new` button on Conversations. No heavy full-height tables.
- [x] **The pane.** It is F's bounded card: a max width about F's, beside the tree, its height fitting its content up to a maximum, with the editor and the footer inside it. It no longer fills half the screen top to bottom.
- [x] **Scaling.** The tree's spacing and its labels scale with the viewport, with `clamp()` or `vw` like the note. At 2560×1440 the tree fills its part of the field instead of sitting as a small cluster. At 400px it still fits its box (the existing check).
- [x] **Behaviour unchanged.** Everything the line, the lights, the pane and the notes do now still works, and the browser check `question-card` passes (update selectors only where markup has to change). Accessibility stays: accessible names, the listbox, the live region and visible focus.
- [x] **Matches the prototype.** With `/tmp/ferro-demo/compare.sh` at 1440×900, 2560×1440 and 400×860, each pair (prototype on top, build below, same mock data) looks the same. The only differences are the ones listed above as deliberate: the prompt text, the placeholder and hint words, the scaled tree at large sizes, and the bounded pane. The final pairs are attached to the Notes as file paths.

## Notes

**Ported** (from `field.css`, `linefield.css`, `pichat.css` at `657bb36`, onto the build's markup in `web/src/main.css`): the field's two ochre radial gradients over `--field`; F's proportional stack (`"Iosevka Aile", "Inter", system-ui, sans-serif`, 13px) for everything but the line, commands, tool calls and the Chat Memory editor; the top bar (`.pd-top`); the line at `top: 56px` with its 4vw padding, `clamp(26px, 4.6vw, 64px)` and bone-50% rule, the hint row, and the output styled as F's suggestion list; the tree at `left: 4vw` and F's `max(260px, min(46vh, …))` top; the note at `right: 6vw; top: 31vh; width: min(440px, 40vw); max-height: 56vh`; F's 22px title, 10px letter-spaced uppercase section labels, 12px quiet lines, `.pd-run` compact grid rows coloured by state, `.pd-btn` buttons; the home note's `clamp(16px, 1.5vw, 21px)` sentences with bone-30% underlines; the ticker at `bottom: 70px`, narrowed while a pane is open; the pane's position, width `min(780px, 54vw)`, box shadow and glow; F's narrow column (top bar, line with 52px top padding, tree, note, ticker).

**Changed, and why:**
- Markup: a `header.top` (`ferro`, the UTC clock, a `sign out` button running the same code as `logout`); the line's placeholder (examples naming the first chatable Agent) and hint row; a `new` button beside the Agent note's Conversations (starts one, as `chat <name>` does); run rows carry `s-<state>`, ids lose their `#` and states read `timed out`; the Chat Memory editor is 7 rows, as F's.
- The tree's box is zoomed by `--s` (set in `Tree`): 1 at 1440×900 (F's exact size), up to `min(width/1440, (height−270)/630)` on larger screens, never past its box; under 760px `min(width/740, fit)`, which matches F's 0.54 at 400px and still fits any tree. Its box keeps `overflow: auto`, capped beside the pane.
- The pane's height is its content's, up to the room between line and ticker (`max-height` instead of F's `bottom: 72px`).
- A long placeholder ends in an ellipsis (`text-overflow`), since the build's prompt is longer than F's `ferro/`.
- Hinted links stay at full opacity (the check asserts it; F used .8).
- The browser check: headings compared by `textContent` (CSS uppercases them), the run list's first row by its `.id`; new assertions for the placeholder, the hint row, the top bar, `sign out` and `new`.

**Remaining differences** (all sizes unless said): the prompt text and placeholder words (deliberate), so the ghost runs off with "…" (at 400px after one word); the home command `agent unpause tomas` is monospace, per this ticket (F's `kbd` inherited the proportional font); content the build says differently or additionally: owner-qualified items (`op/hyttebok#24`), durations without zero padding (`6m 4s`), "is on" not "is reviewing", the "2 issues and 1 pull request…" line, the Agent note's "last unpause" line, `… all: runs --agent maren`, the "last changed … in Conversation #11" line above the editor (pushing the editor below the note's fold at 1440×900), a `Cancel` option and a Chat Memory event (not a tool box) in the pane, the model as `anthropic/…`; the compare script opens `/runs` (all Task Runs) against F's `?state=succeeded`, so the rows differ. At 1440×900 and 400×860 the tree, line, top bar, ticker and note sit on the same pixels; the pane is shorter where its content is (deliberate). At 2560×1440 the tree is scaled 1.78× and sits lower (deliberate); everything else matches.

**Final comparison images** (prototype on top): `/tmp/ferro-demo/final-1440x900/`, `/tmp/ferro-demo/final-2560x1440/`, `/tmp/ferro-demo/final-400x860/` (`home.png`, `agent.png`, `chat.png`, `runs.png`, `taskrun.png`).
