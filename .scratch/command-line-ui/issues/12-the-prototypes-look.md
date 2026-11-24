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

**Status:** ready-for-agent

- [ ] **Layout.** Positions follow the prototype:
  - the tree sits in the lower middle of the field, on the left;
  - the note sits on the right, centred against the tree;
  - the ticker sits along the bottom.

  All of them are placed in viewport units, as F does. The tree still stays in the same place on every view.
- [ ] **Type.** The note, the lists and the pane's prose use F's proportional font and its `clamp()` sizes. Links are underlined, and the colours are F's: bone for text, clay for what needs the Operator. Monospace stays for the line, commands, `kbd`, tool calls and the Chat Memory editor. Section headings are F's quiet, small, letter-spaced labels.
- [ ] **The field.** F's gradient and vignette are back, and so are the lights' glow and halo.
- [ ] **The line.**
  - The prompt has F's size and its place under a thin top bar showing `ferro` and the UTC clock.
  - The top bar also carries a `sign out` link that does what `logout` does.
  - An empty line shows a ghost placeholder of example commands in the new grammar, for example `runs --state failed   agent maren   chat maren`.
  - A hint row under the line reads `/ to type · Tab completes · ↑↓ history · help lists what it takes`.
  - The prompt text itself stays `ferro:<path>$` (spec), not F's `ferro/`.
- [ ] **Lists.** The runs list, the Agent note's Task Runs and Conversations, `agents` and `chats` use F's compact rows (dim, aligned, coloured by state) and F's `new` button on Conversations. No heavy full-height tables.
- [ ] **The pane.** It is F's bounded card: a max width about F's, beside the tree, its height fitting its content up to a maximum, with the editor and the footer inside it. It no longer fills half the screen top to bottom.
- [ ] **Scaling.** The tree's spacing and its labels scale with the viewport, with `clamp()` or `vw` like the note. At 2560×1440 the tree fills its part of the field instead of sitting as a small cluster. At 400px it still fits its box (the existing check).
- [ ] **Behaviour unchanged.** Everything the line, the lights, the pane and the notes do now still works, and the browser check `question-card` passes (update selectors only where markup has to change). Accessibility stays: accessible names, the listbox, the live region and visible focus.
- [ ] **Matches the prototype.** With `/tmp/ferro-demo/compare.sh` at 1440×900, 2560×1440 and 400×860, each pair (prototype on top, build below, same mock data) looks the same. The only differences are the ones listed above as deliberate: the prompt text, the placeholder and hint words, the scaled tree at large sizes, and the bounded pane. The final pairs are attached to the Notes as file paths.
