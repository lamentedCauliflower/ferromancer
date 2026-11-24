# 09: Shell keys: Tab, history and hinting

**What to build:** The line behaves like a shell.
- Tab completes the common prefix of whatever can come next: a command, a subcommand, a flag, or a value (an Agent, a state, a trigger, a repository, a live Run id).
- A second Tab lists the candidates under the prompt.
- ↑ and ↓ walk earlier commands, kept across reloads. Ctrl-C clears the line and Esc leaves it.
- On a phone, a `⇥` button does what Tab does.
- While the Operator types, the Agents the line names light up in the tree, and the rest dim.

There is no live suggestion dropdown.

**Blocked by:** 04 (Task Run lists with flags), 05 (Task Run pane, Chat Run redirect and `run cancel`), 06 (Conversation pane), 07 (Agent note, `agent unpause` and `memory`), so the completer covers the whole grammar

**Status:** ready-for-agent

- [ ] Tab completes the longest common prefix of the candidates for the word under the caret. With nothing more to complete, a second Tab lists them in the output area.
- [ ] The candidates are:
  - command words, subcommands and flag names
  - Agent names: only chatable ones for `chat` and `memory`, only paused ones for `agent unpause`
  - Run states and triggers
  - repositories seen in recent Runs, for `--repo` and `--item`
  - live Task Run ids, for `run cancel`
- [ ] ↑/↓ walk the history: the last 200 commands, without repeating the previous entry, kept in the browser's local storage. It falls back to memory alone when storage is unavailable.
- [ ] Ctrl-C clears the line, and Esc clears the output and leaves the line.
- [ ] On `(pointer: coarse)` a `⇥` button at the end of the line performs Tab.
- [ ] The candidate list is a listbox, with the highlighted option exposed through `aria-activedescendant`.
- [ ] Live hinting: the Agents the half-typed line names are highlighted in the tree, along with their links to their manager, and the rest dim. A line names an Agent through:
  - an Agent argument
  - a typed Run id's Agent
  - Agents with Runs in a typed state, or on a typed item
- [ ] Completion and hinting come from the pure parser module, extended, which still has no DOM.
- [ ] The browser check covers:
  - prefix completion and the double-Tab list for a command, a flag and each kind of value
  - history across a reload
  - Ctrl-C and Esc
  - the `⇥` button under a coarse pointer
  - the listbox semantics
  - hinting for an Agent name, a Run id and a state
