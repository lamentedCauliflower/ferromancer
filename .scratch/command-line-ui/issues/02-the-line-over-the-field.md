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

**Status:** done

- [x] The line sits in the same place and at the same size on every view, with a label. Its prompt is `ferro:<path>$` for the current URL's path. `/` pressed outside any text box focuses it.
- [x] The commands are `home`, `runs`, `run <id>`, `agents`, `agent <name>`, `chats`, `chat <id>`, `help` and `help <command>`. Each navigates to today's URL for that view, and the line clears. Routes are unchanged.
- [x] Enter on an empty line does nothing.
- [x] An unknown first word prints `ferro: no such command: X` in the output area under the prompt. When the word is the name of a command, an Agent or a Run id, it adds a "did you mean" (`did you mean "agent tomas"?`). There are no bare-word commands and no aliases.
- [x] A command's own failure prints one line in the same area, for example `run: no Task Run 9999` or `agent: no Agent named X`. `help` prints a block there. The area clears on the next keystroke, and it is a polite live region.
- [x] Parsing is one pure module with no DOM: line text plus Ferro data in, a parsed command (or an error, with an optional suggestion) out. Later tickets extend it with flags, confirmations and completion.
- [x] The tree places each Agent under its `reportsTo` and the Agents with none under "you", using the layout above. It is fixed in place on every view and scrolls sideways in its own box when wider than the viewport. A `ponytail:` comment notes the design ceiling of about 15 Agents.
- [x] Each light shows the Agent's name and its Role, and is lit while the Agent has a live Run, dim when idle, a ring when paused and clay red when unhealthy, all from polling every 5 seconds. Clicking a light opens its Agent. The light of the Agent being viewed is marked.
- [x] The palette is the spec's base16 Deep Oceanic Next tokens on the root, with an explicit body background.
- [x] Every GET is cached by URL. Navigating keeps the old view up until the new view's data is in, or for at most 600 ms, so there are no blank frames.
- [x] Under 760px the page is one column: the line, the tree zoomed to fit, the answer, the ticker area.
- [x] Today's views render inside the shell and keep working.
- [x] The headless-Chromium browser check covers:
  - each navigation command landing on its URL
  - empty Enter doing nothing
  - the unknown-command and did-you-mean lines
  - `help` output
  - the lights' states from the mock API

  Every existing check still passes.

## Notes

- Built: `web/src/shell.jsx` (the shell: `Line`, the tree of lights, the answer area, the ticker, and the hold-the-old-view `useShown`), `web/src/line.js` (the parser), `web/src/data.js` (routes, `navigate`/`click`, the URL-keyed cache with `getJSON`/`prefetch`/`useJSON`), the shell's CSS appended to `web/src/main.css` (Deep Oceanic Next tokens on `:root`, explicit body background). `web/src/main.jsx` keeps today's views, now `OldViews` inside the shell's `<main>` (astryx `Theme` in dark mode, so they sit on the field); the shell's own parts use no astryx. No npm change, so `nix/web.nix`'s `npmDepsHash` is untouched.
- Parser interface: `parse(line, { agents, runs })` returns `{ type: "empty" }`, `{ type: "go", to, check? }` (open `to`; if `check.url` is 404, print `check.error` instead), `{ type: "print", lines }` or `{ type: "error", message, suggestion? }`. The commands are one table (usage, about, example, argument pattern, a `go` function), which `help` also reads; later tickets add flags, `[y/N]` and completion to that table. `agent X` is decided from the Agents list; `run <id>` and `chat <id>` are looked up first (`GET /api/runs/<id>`, `/api/conversations/<id>`), since the Runs list only holds the latest.
- Old views read the cache too: their GETs go through `getJSON` and their first state is seeded from `cached(url)`, and each is keyed by its id, so the held view is followed by one drawn from cache instead of a blank. Their error texts are the same for 404, and now carry the response text for other statuses.
- Deliberate choices: an error keeps the typed text on the line for editing (a navigation or `help` clears it); the output is an `<output aria-live="polite">` overlaid under the line so nothing moves; `home` and `runs` both go to `/` (today's Run list is `/`); `chat <id>` takes ids only until ticket 06. The ticker (last 6 finished Task Runs) and each light's accessible name `name, Role: state` (ticket 03 swaps Role for Title) are in already, since the narrow column and the lights' test needed them. The "asks you" label, the "you" light's Escalation counts (still the old header's) and flares are left to 05 and 08. The tree is zoomed to fit by the stepwise `zoom` of the prototype (under 760, 560 and 420px), not computed.
- Checks: `nix/tests/question-card.js` is extended, every old assertion kept. New: the line and tree rects identical on five views, the prompt per URL, the lights (name and Role, working / idle / paused / broken from the mock API, the tree's depth, Role order and centring, the viewed light's `aria-current`, a click opening its Agent, a light dimming after a poll with no reload, the ticker link), the old view held through a 400 ms-late Agent page (sampled every 25 ms: no frame without one of the two pages, the prompt already new), `/` focusing the line but not stealing from a textarea, all seven navigation commands to their URLs with the line cleared, empty and blank Enter changing nothing, the unknown-command line with and without a did-you-mean (Agent, Run id, command typo) clearing on the next key, `run 9999`, `agent nobody` and `run abc`, `help`, `help agent`, `help nope`, the 400 px column order with no sideways scroll, the palette.
- Ran: red first, with the new assertions and no shell: `nix build .#checks.x86_64-linux.question-card` failed waiting for `ferro:/$` (the old assertions before it passed). Green after: `nix build` of `web.nix` (builds), then `nix build .#checks.x86_64-linux.question-card` printed `question card: ok`, and two `--rebuild` re-runs did too (~12 s each). Also ran the script against `web/dist` with the flake's Chromium and looked at screenshots at 1280 and 400 px.
- Not exercised: the parser has no test of its own (the spec says the browser check is its seam); 401 handling, Tab, history, hinting and `[y/N]` are later tickets; the full `nix flake check` was not run (only the web build and `question-card`, the one check this touches).
