# 02: The line over the field

**What to build:** The new UI's shell, as specified in `.scratch/command-line-ui/spec.md`. Opening the Ferro shows one command line pinned in the same place on every view, with a prompt that shows where the Operator is (`ferro:/agents/tomas$`), and the Agents as a tree of lights under "you", fixed in place, in the Operator's Deep Oceanic Next palette. Typing a navigation command opens its view, and the line clears. Today's Run list, Run detail, Agent page and Conversation views are drawn inside the new shell, unchanged, in the answer area beside the tree and the pane: nothing the Operator can do today is lost. Later tickets replace each of them (expand–contract: this ticket is the expand).

Port from the prototype (branch `prototype/web-redesign`, commit `657bb36`): the field's layout, lights and CSS, the cached-GET data hooks and the hold-the-old-view navigation. Do not port the variant switcher, the mock backend, the address-bar grammar or the suggestion dropdown.

Tree layout, from the prototype (a tidy tree: leaves left to right, a parent centred over its children, children ordered by Role):

```js
const kids = {};
[...agents].sort(byRole).forEach((a) => (kids[a.reports_to ?? "@op"] ??= []).push(a.name));
const place = (n, depth) => {
  const ch = kids[n] ?? [];
  ch.forEach((c) => place(c, depth + 1));
  pos[n] = { x: ch.length ? (pos[ch[0]].x + pos[ch.at(-1)].x) / 2 : x++, y: depth };
};
place("@op", 0);
```

**Blocked by:** None (can start immediately). Ticket 01 guarantees that the layout's input has no cycles, but it does not gate this work.

**Status:** ready-for-agent

- [ ] The line sits in the same place and at the same size on every view, with a label. Its prompt is `ferro:<path>$` for the current URL's path. `/` pressed outside any text box focuses it.
- [ ] The commands are `home`, `runs`, `run <id>`, `agents`, `agent <name>`, `chats`, `chat <id>`, `help` and `help <command>`. Each navigates to today's URL for that view, and the line clears. Routes are unchanged.
- [ ] Enter on an empty line does nothing.
- [ ] An unknown first word prints `ferro: no such command: X` in the output area under the prompt. When the word is the name of a command, an Agent or a Run id, it adds a "did you mean" (`did you mean "agent tomas"?`). There are no bare-word commands and no aliases.
- [ ] A command's own failure prints one line in the same area, for example `run: no Task Run 9999` or `agent: no Agent named X`. `help` prints a block there. The area clears on the next keystroke, and it is a polite live region.
- [ ] Parsing is one pure module with no DOM: line text plus Ferro data in, a parsed command (or an error, with an optional suggestion) out. Later tickets extend it with flags, confirmations and completion.
- [ ] The tree places each Agent under its `reportsTo` and the Agents with none under "you", using the layout above. It is fixed in place on every view and scrolls sideways in its own box when wider than the viewport. A `ponytail:` comment notes the design ceiling of about 15 Agents.
- [ ] Each light shows the Agent's name and its Role, and is lit while the Agent has a live Run, dim when idle, a ring when paused and clay red when unhealthy, all from polling every 5 seconds. Clicking a light opens its Agent. The light of the Agent being viewed is marked.
- [ ] The palette is the spec's base16 Deep Oceanic Next tokens on the root, with an explicit body background.
- [ ] Every GET is cached by URL. Navigating keeps the old view up until the new view's data is in, or for at most 600 ms, so there are no blank frames.
- [ ] Under 760px the page is one column: the line, the tree zoomed to fit, the answer, the ticker area.
- [ ] Today's views render inside the shell and keep working.
- [ ] The headless-Chromium browser check covers:
  - each navigation command landing on its URL
  - empty Enter doing nothing
  - the unknown-command and did-you-mean lines
  - `help` output
  - the lights' states from the mock API

  Every existing check still passes.
