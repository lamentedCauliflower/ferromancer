# 09: Shell keys: Tab, history and hinting

**What to build:** The line behaves like a shell.
- Tab completes the common prefix of whatever can come next: a command, a subcommand, a flag, or a value (an Agent, a state, a trigger, a repository, a live Run id).
- A second Tab lists the candidates under the prompt.
- ↑ and ↓ walk earlier commands, kept across reloads. Ctrl-C clears the line and Esc leaves it.
- On a phone, a `⇥` button does what Tab does.
- While the Operator types, the Agents the line names light up in the tree, and the rest dim.

There is no live suggestion dropdown.

**Blocked by:** 04 (Task Run lists with flags), 05 (Task Run pane, Chat Run redirect and `run cancel`), 06 (Conversation pane), 07 (Agent note, `agent unpause` and `memory`), so the completer covers the whole grammar

**Status:** done

- [x] Tab completes the longest common prefix of the candidates for the word under the caret. With nothing more to complete, a second Tab lists them in the output area.
- [x] The candidates are:
  - command words, subcommands and flag names
  - Agent names: only chatable ones for `chat` and `memory`, only paused ones for `agent unpause`
  - Run states and triggers
  - repositories seen in recent Runs, for `--repo` and `--item`
  - live Task Run ids, for `run cancel`
- [x] ↑/↓ walk the history: the last 200 commands, without repeating the previous entry, kept in the browser's local storage. It falls back to memory alone when storage is unavailable.
- [x] Ctrl-C clears the line, and Esc clears the output and leaves the line.
- [x] On `(pointer: coarse)` a `⇥` button at the end of the line performs Tab.
- [x] The candidate list is a listbox, with the highlighted option exposed through `aria-activedescendant`.
- [x] Live hinting: the Agents the half-typed line names are highlighted in the tree, along with their links to their manager, and the rest dim. A line names an Agent through:
  - an Agent argument
  - a typed Run id's Agent
  - Agents with Runs in a typed state, or on a typed item
- [x] Completion and hinting come from the pure parser module, extended, which still has no DOM.
- [x] The browser check covers:
  - prefix completion and the double-Tab list for a command, a flag and each kind of value
  - history across a reload
  - Ctrl-C and Esc
  - the `⇥` button under a coarse pointer
  - the listbox semantics
  - hinting for an Agent name, a Run id and a state

## Notes

- Completion and hinting are two more exports of `web/src/line.js`, reading `COMMANDS` and the parser's tokens: `complete(line, caret, ferro)` returns `{ start, end, words, common }` (the word under the caret and its span, what can take its place, their longest common prefix) and `hint(line, ferro)` the names of the Agents the line names. `complete` parses the line before the word and reads the last token's `as`: a flag awaiting its value offers its values, else the next positional's values, a subcommand verb (right after the command) and the flags not given yet; after a `rest` argument or a word the parser rejected it offers nothing. No second grammar. Values come from one `SOURCES` table keyed by the spec's `from` (`agents`, `chatable`, `paused`, `runs`, `live`, `repos`, `items`, `states`, `commands`): `words(ferro)` for the completer, `hint(value, ferro)` for the hinter. `chat` and `memory` take `chatable`, `agent unpause` `paused`, `run cancel` `live`, `--state` `from: "states"` beside its `values`, `--item` `items` (`repo#`, no space after, for the number). Command words are sorted; everything else is in the source's own order (states in their lifecycle's, flags in the table's).
- Keys (`Line` in `web/src/shell.jsx`): Tab completes `common` (a lone candidate gets a space, unless it ends in `#` or is not at the line's end); with nothing to add, a second Tab (the previous key was a Tab) lists the candidates in the output area as a listbox (`ul role=listbox`, `li role=option`; the line is a `combobox` with `aria-controls`, `aria-expanded` and `aria-activedescendant`). Beyond the ticket: each further Tab walks the options and puts the one walked to on the line (nothing is highlighted when the list opens), and a click on an option takes it. Any other key closes the list. ↑/↓ walk `web/src/history.js` (200, no repeat of the previous entry, `localStorage` under `ferro.history`, in memory alone when reading or writing it throws), keeping what was typed for the way back down. Every line the Operator enters is remembered, an error line included, as in a shell; answers to a `[y/N]` are not. Ctrl-C clears the line, the output and a pending question; Esc clears the output and the question and blurs the line, keeping what was typed. The `⇥` button is always rendered and shown by `@media (pointer: coarse)`; its mousedown is prevented so the line keeps the focus (and a phone its keyboard).
- Hinting: `Line` reports `hint(text, ferro)` on every change as a space-joined string (so the Shell does not re-render the pane on every keystroke); `Tree` marks those lights `hint` and their links to their manager, and dims the others (`.hinting`, opacity .2, no transition so it reads at once). A line naming nobody changes nothing. A name must be typed whole to name its Agent (`agent bo` names nobody). Sources: an Agent argument or `--agent`; the Agent of a Run id (`run`, `run cancel`); the Agents with a Task Run in a `--state`, or on an `--item`. Only the latest 60 Runs are known, so an older Run id completes and names nothing (a `ponytail:` note in `line.js`); `--repo` and `--trigger` name no Agent, since the ticket did not list them.
- 03a: after `help` the lights under the output can be clicked once Esc has cleared it (`.line output:empty` has no box). The check shows with `elementFromPoint` that `help` covers boss's light and Esc uncovers it, then clicks it with real mouse events.
- 06a: Esc (and Ctrl-C) call `ask(null)`; the check asks `agent unpause pa`, presses Esc and sends `y`, which is then an unknown command and posts nothing.
- Check (`nix/tests/question-card.js`, a new section before the narrow-column one): prefix completion and the double-Tab list for a command (`ag`, `ru`, `hel`, `help ru`), a subcommand, flags (all, minus the given ones), each kind of value (state, trigger, `--agent`, chatable for `chat` and `memory`, paused for `agent unpause`, repository, `--item`, live id for `run cancel`), where Tab offers nothing (a message, a given id, an unknown flag), a word in the middle of the line, the listbox's roles and `aria-activedescendant` through a walk, the click on an option; history (no repeat in a row, the draft kept, across a reload, 200 kept with the oldest dropped, refused storage via `Page.addScriptToEvaluateOnNewDocument`); Ctrl-C, Esc, the click-through, the pending question; hinting for an Agent name, a Run id, a state and an item (lit set, the others' opacity, the links, nothing for nobody or a half-typed name, cleared by Ctrl-C); the `⇥` button hidden with a fine pointer and, under `Emulation.setDeviceMetricsOverride` (mobile) with `setTouchEmulationEnabled`, shown at the line's end, completing, listing and walking by mouse events with the focus kept. The check's overall timeout went from 90 s to 150 s: it now runs about a minute.
- Ran: red first, `node nix/tests/question-card.js` against the built `web/dist` (the earlier checks passing, then timing out on the first Tab). A mutation (dropping `ask(null)` from Esc) made the check fail on the withdrawn question. Green after: `nix build .#checks.x86_64-linux.question-card` and two `--rebuild` re-runs, each `question card: ok`. The "15 Agents: the tree fits its box" flake did not show in these runs, so I changed nothing for it.
- Not exercised: real touch events (the check taps with the mouse under touch emulation), a phone's keyboard, and the Rust and VM tiers (no backend change). Not done: Shift-Tab (left to the browser), completing `--before` or the message of `chat`.
