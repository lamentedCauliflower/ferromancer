# Spec: the command-line UI

Status: ready-for-agent

## Problem Statement

The Operator runs a Ferro and checks on it through the web UI. Today's UI is a stack of generic pages: a Run table, an Agent page, a chat page, all built from a general-purpose design system. Every question the Operator has ("who is working?", "what needs me?", "what did tomas do on #431?") takes a click into a page and a scan of a table. Nothing on screen shows the Ferro as what it is: a small family of Agents under the Operator, some lit with work and some waiting on them. The Operator lives in a terminal and a tiling desktop, and the UI looks and drives like neither. They want to type where they want to go, the way they would in a shell, with the state of the whole Ferro always in view.

A throwaway prototype tried six designs against a mock of the API. The Operator picked the one that puts a single command line over a fixed tree of the Agents ("F"). This spec turns that into the real UI, and makes the line behave like a command-line tool rather than the prototype's address bar.

## Solution

The whole UI is one page:

- **The line.** A prompt pinned in the same place on every view, showing where the Operator is, as a shell shows its working directory (`ferro:/runs/431$`). Commands are verbs with flags (`runs --state failed --agent tomas`, `run cancel 431`, `chat maren hello`). A command opens its view, and the line clears to a fresh prompt. Tab completes, ↑/↓ walk history, and errors print one line under the prompt, as on stderr. Commands that cannot be undone ask `[y/N]` on the line.
- **The field.** The Agents as a tree of lights under "you" (the Operator), fixed in place on every view. Each light shows its Agent's name and Title. It is lit while the Agent has a live Run, dim when idle, a ring when paused, and clay red when unhealthy. A label appears under it when the Agent needs the Operator. While the Operator types, the lights the half-typed line names come up and the rest dim.
- **Beside the tree,** what the command answered: the "who is working / what needs you" note at home, an Agent's details and Chat Memory, or a list of Runs or Conversations.
- **A Pi-style pane** for a Conversation, with its own multi-line composer, or for a Task Run, read only. A Chat Run is only ever shown as its Conversation.
- **A ticker** of recently finished Task Runs along the bottom.

The UI wears the Operator's base16 Deep Oceanic Next palette. Everything that can be typed can also be clicked, and on a touch screen a `⇥` button stands in for Tab. Signed out, the browser goes straight to the Gitea login. `logout` signs the Operator out of both the Ferro and Gitea.

## User Stories

### The line

1. As an Operator, I want one command line pinned in the same place on every view, so that I always know where to type and nothing moves when I navigate.
2. As an Operator, I want the prompt to show where I am (`ferro:/agents/tomas$`), so that I know my location the way a shell shows its working directory.
3. As an Operator, I want to press `/` from anywhere outside a text box to focus the line, so that I never reach for the mouse to start typing.
4. As an Operator, I want commands as verbs with flags (`runs --state failed`), so that the UI drives like the command-line tools I already use.
5. As an Operator, I want exactly one way to say each thing, with no shorthand aliases, so that what I type is predictable and `help` stays short.
6. As an Operator, I want an unknown first word answered with `ferro: no such command: X` and a "did you mean" suggestion, so that a typo teaches me the right command instead of guessing what I meant.
7. As an Operator, I want Enter on an empty line to do nothing, so that a stray Enter never navigates me away.
8. As an Operator, I want Tab to complete the common prefix of a command, flag or value, so that I type as little as in a shell.
9. As an Operator, I want a second Tab to list the candidates under the prompt, so that I can see my options without a dropdown flickering while I type.
10. As an Operator, I want Tab to complete Agent names, Run states, triggers, repositories and command words, so that I rarely type a full name.
11. As an Operator, I want ↑ and ↓ to walk my earlier commands, kept across reloads in my browser, so that I can repeat and edit what I ran before.
12. As an Operator, I want Ctrl-C to clear the line and Esc to leave it, so that the keys do what my fingers expect.
13. As an Operator, I want a failed or view-less command's result printed as one line under the prompt that clears on my next keystroke, so that I get feedback without dialogs or toasts.
14. As an Operator, I want `help` to list every command and `help <command>` to show one command's flags and an example, so that I can learn the line from the line itself.
15. As an Operator, I want multi-line output such as help and candidate lists to appear in the same place under the prompt, and clear on my next keystroke or Esc, so that output always appears in one place.
16. As an Operator, I want the Agents my half-typed command names to light up in the tree before I press Enter, so that I see what the command is about before I run it.
17. As an Operator on a phone, I want a `⇥` button at the end of the line, so that I can complete without a Tab key.
18. As an Operator using a screen reader, I want the candidate list to be a proper listbox whose active option is announced, so that completion works without sight.

### Commands

19. As an Operator, I want `home`, so that I can return to the "who is working / what needs you" note.
20. As an Operator, I want `runs` to list the latest 60 Task Runs, so that I can see recent work at a glance.
21. As an Operator, I want `runs --agent A --state S --repo R --trigger T` with any combination of flags, so that I can find any Task Run quickly.
22. As an Operator, I want `runs --item repo#N`, so that I can see every Task Run on one issue or pull request, however long ago.
23. As an Operator, I want the list to end with `… older: runs --before N`, clickable or typed, so that I can page back through all past Task Runs.
24. As an Operator, I want `run <id>` to open that Task Run in the pane, so that I can read its transcript.
25. As an Operator, I want `run <id>` for a Chat Run's id, and an old `/runs/<id>` link to a Chat Run, to open its Conversation instead, so that a chat is only ever shown as its Conversation.
26. As an Operator, I want `run cancel <id>` to stop a live Task Run after I confirm on the line, so that I can kill runaway work without leaving the keyboard.
27. As an Operator, I want `agents` to list every Agent with its Title, Role and whether it is working, idle or needs me, so that I can scan the family.
28. As an Operator, I want `agent <name>` to show the Agent's description, Title, Role, model, manager, spend today against its cap, timeout, concurrency, its Task Runs and Conversations, so that one view tells me everything about it.
29. As an Operator, I want `agent unpause <name>` to unpause a paused Agent after I confirm on the line, so that capped work can resume.
30. As an Operator, I want `agent unpause` on an Agent that is not paused to say so on the error line, so that I know nothing happened.
31. As an Operator, I want `chats` and `chats --agent A` to list Conversations newest first with their titles, so that I can find an old discussion.
32. As an Operator, I want `chat <name>` to start a new Conversation with a chatable Agent, so that I can begin discussing something.
33. As an Operator, I want `chat <name> <message>` to start a Conversation and send the message in one go, so that a quick question is one command.
34. As an Operator, I want `chat <id>` to reopen a Conversation, so that I can pick up where we left off.
35. As an Operator, I want `chat` with an Agent that is not chatable to say so on the error line, so that I know why nothing opened.
36. As an Operator, I want `memory <name>` to open that Agent's Chat Memory editor, so that I can correct or prune what it remembers.
37. As an Operator, I want `logout` to end my Ferro session and my Gitea session, so that signing out actually signs me out.

### Confirming

38. As an Operator, I want `run cancel` and `agent unpause` to ask on the line, for example `cancel Task Run 431? Its processes stop and it cannot be resumed. [y/N]`, so that I confirm in the same place I typed.
39. As an Operator, I want anything but `y` and Enter to decline, so that a slip of the keyboard never cancels a Run.
40. As an Operator, I want the same confirmation when I cancel or unpause by clicking, so that the mouse is no less careful than the keyboard.

### The field

41. As an Operator, I want the Agents drawn as a tree under "you", following each Agent's manager, so that I see the family the way I declared it.
42. As an Operator, I want the tree fixed in the same place on every view, so that opening a Run or Conversation never moves it.
43. As an Operator, I want each light to show its Agent's name and Title, falling back to its Role, so that I know who is who.
44. As an Operator, I want a light lit while its Agent has a live Run, dim when idle, a ring when paused and clay red when unhealthy, so that the field shows the Ferro's state without reading.
45. As an Operator, I want a light to say "asks you", "paused" or "broken" under it when the Agent needs me, so that what needs me stands out.
46. As an Operator, I want the light of the Agent I am looking at marked, so that the tree shows where I am.
47. As an Operator, I want the open Run's or Conversation's light to flare on each new step, so that I can see it working.
48. As an Operator, I want the "you" light to show how many issues and pull requests are escalated to me, each a link to my assigned view in Gitea, so that I know when the factory needs me without the UI duplicating Gitea.
49. As an Operator using a screen reader, I want each light's accessible name to carry its state (for example "tomas, Lead planner: paused"), so that state is never only a colour.
50. As an Operator, I want a tree wider than my screen to scroll sideways in its own box, so that a big Ferro never breaks the page.
51. As an Operator, I want to click any light to open its Agent, so that the mouse works too.
52. As an Operator, I want the lights to update every few seconds, so that the field is live.

### Home and lists

53. As an Operator, I want the home note to say in sentences who is working on what and for how long, so that I read the Ferro's state like a status line.
54. As an Operator, I want the home note to list every open question an Agent asked me across all Conversations, each linking to its Conversation, so that I never miss one.
55. As an Operator, I want the home note to name paused Agents with when they resume and the command that unpauses them, so that I know how to unblock them.
56. As an Operator, I want the home note to name unhealthy Agents with the reason, so that I can fix their config.
57. As an Operator, I want the home note to say "Nothing needs you." when nothing does, so that a quiet Ferro is clearly quiet.
58. As an Operator, I want a ticker of the last few finished Task Runs along the bottom, each a link, so that recent outcomes are always in view.
59. As an Operator, I want every row in a list clickable, so that I can browse with the mouse.

### The pane

60. As an Operator, I want a Conversation shown like Pi's terminal: my messages on a block, the Agent's Markdown bare, each tool call a box shaded by how it went, with its last five lines of output, so that it reads like the harness it runs.
61. As an Operator, I want to expand a tool call's full output by clicking it, so that I can dig in when five lines are not enough.
62. As an Operator, I want the Conversation's own multi-line composer, with Enter to send and Shift+Enter for a new line, so that I can write real messages.
63. As an Operator, I want Esc in the composer to move focus to the line, so that I can switch from talking to commanding with one key.
64. As an Operator, I want the composer focused when I open a Conversation, so that I can type straight away.
65. As an Operator, I want the Agent's reply to stream in live, so that I see it think and work.
66. As an Operator, I want a live Conversation to open with its history already drawn, never empty, so that reopening does not flicker.
67. As an Operator, I want an Agent's `ask_operator` question shown as a selector in the pane, answerable with ↑/↓ and Enter or by click, with Esc to leave it unanswered, so that I can answer without the mouse.
68. As an Operator, I want a text question to take a typed answer, so that open questions work too.
69. As an Operator, I want answered questions to show what I answered, so that the record is clear.
70. As an Operator, I want a Chat Memory update shown as its own event rather than an ordinary tool call, so that I notice when the Agent changes what it remembers.
71. As an Operator, I want the pane's footer to show the Agent's model, and whether it is here (with tokens and cost since it joined) or away until my next message, so that I know what a Chat Run is costing.
72. As an Operator, I want a Task Run in the same pane, read only, saying it takes no messages, with a cancel control while it is live, so that Task Runs and Conversations look alike but cannot be confused.
73. As an Operator, I want a Task Run's header to link to its issue or pull request in Gitea, so that I can see what it was working on.
74. As an Operator, I want a Task Run's footer to show its state, duration and cost, and its exit reason once it ends, so that I can judge how it went.
75. As an Operator, I want a Task Run whose transcript has expired to say so, so that an empty pane is never a mystery.
76. As an Operator, I want `close` in the pane's header to return me to the list I came from, so that the pane is easy to dismiss.
77. As an Operator, I want Markdown tables rendered as tables, so that Agents' summaries read well.
78. As an Operator, I want Agent output never able to run script or inject markup into my page, so that a hostile issue cannot take over my session.

### Chat Memory

79. As an Operator, I want the Chat Memory editor to show its size against the cap, and when and in which Conversation it last changed, so that I know what I am editing.
80. As an Operator, I want save to be refused over the cap, saying so, so that nothing over the cap is silently cut.
81. As an Operator, I want unsaved edits marked as not saved yet, so that I don't navigate away and lose them.

### Navigation and sign-in

82. As an Operator, I want navigating to keep the old view up until the new one's data is in, so that I never see a blank frame.
83. As an Operator, I want every view to have a URL that reopens it, with today's routes unchanged, so that the Run links in Gitea comments keep working.
84. As an Operator, I want opening the UI while signed out to take me straight to the Gitea login, so that there is no signed-out page to click through.
85. As an Operator, I want a session that expires while the UI is open to send me to the Gitea login on the next request, so that I am never left looking at a half-working page.
86. As an Operator, I want the UI in my own base16 Deep Oceanic Next colours, so that it sits with the rest of my desktop.
87. As an Operator on a narrow screen, I want the line, then the tree zoomed to fit, then the answer, then the ticker, in one column, so that the UI works on my phone.

### Configuration

88. As an Operator, I want to give an Agent an optional Title in its Nix config, so that the tree shows a job name such as "Lead planner".
89. As an Operator, I want an Agent without a Title shown by its Role, so that the Title stays optional.
90. As an Operator, I want a `reportsTo` that names no Agent rejected at build time with a clear message, so that a typo never breaks the tree.
91. As an Operator, I want a `reportsTo` cycle rejected at build time, naming the Agents in it, so that the tree always has a root.

## Implementation Decisions

### Scope

- The new UI replaces the current one completely. The current views, the astryx dependency and the astryx theme package are deleted. There is no flag to switch between the two.
- The code is ported selectively from the prototype (branch `prototype/web-redesign`, commit `657bb36`, files `VariantLineField`, `PiChat`, and the `layout`, `Light` and `AgentNote` parts of `VariantField`, plus the `data` hooks). The variant switcher, the mock backend and the five unpicked variants are not ported. The prototype's address-bar grammar and live suggestion dropdown are replaced by the shell model below.
- The ADRs are untouched. The v1 spec's "Web UI" implementation section, which describes astryx components, is superseded by this spec.

### Configuration (Nix module)

- New option `agents.<name>.title`: null or string, default null. Display-only, like `reportsTo`. It grants nothing and is carried into the Agents configuration the backend reads and into the Config Mirror alongside `reportsTo`.
- New assertions in the Ferromancer module:
  - A `reportsTo` that names no declared Agent fails, naming both Agents.
  - A `reportsTo` cycle (including an Agent reporting to itself) fails, naming the Agents in the cycle.
- The options documentation is regenerated.

### API (backend)

- `GET /api/agents` and `GET /api/agents/{name}` gain `title` (nullable).
- Each row of `GET /api/runs` gains `conversation` (nullable): the Conversation a Chat Run serves. It is null for a Task Run. The database already records it.
- `GET /api/runs` gains an `issue` query parameter, combined with `repo` (both must be given for `--item repo#N`). It goes into the same filtered query as the existing agent, state, repo and trigger filters, so it works with the `before` cursor.
- `GET /api/runs` gains `task=true`, which leaves out Chat Runs in the same filtered query, so a `runs` page stays 60 Task Runs long (added in ticket 04). Without it, or with `task=false`, every Run is listed; the lights need the Chat Runs.
- New `GET /api/questions`: every unanswered `ask_operator` question across all Conversations, each with its Conversation id and Agent, newest first. It replaces the prototype's per-Conversation fan-out, which only looked at the four most recent Conversations. The per-Conversation questions endpoint stays for the pane.
- `GET /api/runs/{id}` gains `conversation` too, so `run <id>` and `/runs/<id>` can redirect a Chat Run to its Conversation from one request.
- No per-Run cost or tokens in the Runs list: the new UI does not show them there.
- Auth is unchanged. Page loads without a session already redirect to `/auth/login`, and API calls already answer 401.

### The line (command model)

- **Navigating shell, not a REPL.** A command that has a view navigates to its URL, and the line clears. There is no scrollback of earlier output.
- **Prompt:** `ferro:<path>$`, where `<path>` is the current URL's path.
- **Grammar:** the first word is the command. Some commands take a subcommand verb (`run cancel`, `agent unpause`). Flags are `--name value`. An unknown first word gives `ferro: no such command: X` plus a "did you mean" from the closest command, or from the matching Agent or Run id when the word is one (`did you mean "agent tomas"?`). There are no bare-word shortcuts and no aliases.
- **Commands (the complete v1 set):**

  | Command | Effect |
  |---|---|
  | `home` | The home note (`/`). |
  | `runs [--agent A] [--state S] [--repo R] [--trigger T] [--item repo#N] [--before ID]` | Task Runs, 60 a page, filtered. The list ends with `… older: runs <same flags> --before N` when there are more. |
  | `run <id>` | The Task Run in the pane. A Chat Run's id goes to its Conversation. |
  | `run cancel <id>` | Confirm, then cancel. Only a live Run can be cancelled; otherwise an error line. |
  | `agents` | Every Agent: name, Title, Role, working / idle / needs you. |
  | `agent <name>` | The Agent's note. |
  | `agent unpause <name>` | Confirm, then unpause. A not-paused Agent gives an error line. |
  | `chats [--agent A]` | Conversations, newest first. |
  | `chat <name> [message…]` | Start a Conversation with a chatable Agent, sending the message if given, and open it. |
  | `chat <id>` | Reopen a Conversation. A number is an id; anything else is an Agent name. |
  | `memory <name>` | The Agent's note, scrolled to and focused on its Chat Memory editor. A non-chatable Agent gives an error line. |
  | `help [command]` | Every command with one line each, or one command's flags and an example. |
  | `logout` | End the Ferro session, then go to Gitea's sign-out. |

- **Output area:** one region directly under the prompt. It holds either a single error or result line (`run: no Task Run 9999`) or a block (help, a candidate list). It clears on the next keystroke or on Esc. There are no toasts and no `alert()`.
- **Confirmation:** `run cancel` and `agent unpause` put a question in the output area and switch the line into a `[y/N]` state. Only `y` then Enter acts; anything else declines and says so. The wording keeps the prototype's:
  - `cancel Task Run <id>? Its processes stop and it cannot be resumed. [y/N]`
  - `unpause <name>? It may spend up to its daily cost cap again from now. [y/N]`

  The same confirmation is used when the action is clicked: the click puts the question on the line.
- **Keys:**
  - Tab completes the longest common prefix of the candidates for the word under the caret. A second Tab with nothing more to complete lists them in the output area.
  - The candidates are command words, subcommands and flag names, plus each flag's or argument's values: Agent names (only chatable ones for `chat` and `memory`, only paused ones for `agent unpause`), Run states, triggers, repositories seen in recent Runs, and live Run ids for `run cancel`.
  - ↑/↓ walk the history: the last 200 commands, deduplicated against the previous entry, kept in the browser's local storage. It degrades to in-memory when storage is unavailable.
  - Ctrl-C clears the line, Esc clears output and blurs, and `/` outside any text box focuses the line.
- **Touch:** on `(pointer: coarse)`, a `⇥` button at the end of the line performs Tab.
- **Live hinting:** the line is parsed on every keystroke, and the Agents it names (an Agent argument, the Agent of a typed Run id, the Agents with Runs in a typed state or on a typed item) are highlighted in the tree. The rest of the tree dims.
- **Accessibility:** the line has a label. The candidate list is a listbox, with the highlighted option exposed through `aria-activedescendant`. The output area is a polite live region.
- **Structure:** the parser and completer are one pure module: line text plus Ferro data in, a parsed command, candidates and hinted Agents out. Rendering only draws what it returns. The module has no DOM.

### The field

- **Layout:** the tree layout is the prototype's, ported. Each Agent is placed under its `reportsTo`, or under "you" when it has none. Children are ordered by Role, and a parent is centred over its children:

  ```js
  // From the prototype (VariantField): a tidy tree, leaves left to right, a parent centred over its children.
  const kids = {};
  [...agents].sort(byRole).forEach((a) => (kids[a.reports_to ?? "@op"] ??= []).push(a.name));
  const place = (n, depth) => {
    const ch = kids[n] ?? [];
    ch.forEach((c) => place(c, depth + 1));
    pos[n] = { x: ch.length ? (pos[ch[0]].x + pos[ch.at(-1)].x) / 2 : x++, y: depth };
  };
  place("@op", 0);
  ```

  The Nix assertions guarantee every `reportsTo` resolves and the tree has no cycles, so the layout does not defend against either.
- The tree has a fixed position on every view and scrolls horizontally in its own box when wider than the viewport. It is designed for about 15 Agents, which is to be noted as a deliberate ceiling.
- **Light state:**
  - Unhealthy → broken (clay). Paused → out (a ring). Has a live Run → lit. Otherwise dim.
  - The need label is "broken", then "paused", then "asks you" (from `GET /api/questions`).
  - The accessible name is "name, Title-or-Role: state[, need]".
- **Streams:** the lights' state comes only from polling, every 5 seconds: Agents, the latest Runs, open questions and Escalation counts. Only the Run or Conversation open in the pane holds an SSE stream, and only that Agent's light flares per step. This keeps the page within the browser's 6-connections-per-origin limit on the Ferro's plain HTTP.
- **"you" light:** the Escalation counts, each linking to the Operator's assigned issues or pull requests in Gitea.
- The home note, the Agent note, the lists and the ticker are as in the prototype.

### The pane

- **Conversation pane** (the prototype's PiChat):
  - The Operator's messages sit on a block, and the Agent's Markdown is bare.
  - Tool calls are boxes shaded pending / ok / error, showing the last 5 output lines, and expand on click.
  - `ask_operator` is a keyboard selector (↑/↓ Enter, Esc cancels), with a text input for text questions.
  - Chat Memory updates are their own event.
  - The editor sits between two rules.
  - The footer shows "here · tokens · cost since it joined", or "away · your next message brings it back", plus the provider and model.
  - The pane draws the saved transcript until the live stream replays, so it never opens empty.
- **Task Run pane:** the same layout, read only.
  - The editor's place holds "A Task Run takes no messages" and, while the Run is live, a cancel control that goes through the line's confirmation.
  - The header links to the Gitea item, and the footer shows state, duration and cost.
  - The pane shows the exit reason once the Run ends, and the expired-transcript notice when the transcript is gone.
- **Chat Run redirect:** when the Run record has a `conversation`, the URL is replaced with the Conversation's.
- **Markdown** is rendered by `react-markdown` with `remark-gfm` (tables, task lists, strikethrough). Raw HTML in Agent output is not rendered. No `innerHTML` is used anywhere for Agent content. Versions are pinned exactly.

### Data, navigation and auth (client)

- Every GET is cached by URL. A view drawn again starts from what it last showed, then refreshes. Navigation keeps the old view up until the new view's data is in, or for at most 600 ms.
- Any mutation (send, cancel, unpause, save, answer) triggers a refresh of everything shown.
- Routes are unchanged but for the Task Run list: `/` (the home note), `/runs` (the Task Run list, its filters as query parameters), `/runs/:id`, `/agents`, `/agents/:name`, `/chat`, `/chat/:id`. Commands navigate to these.
- Any 401 from the API sets `location` to `/auth/login`. `logout` POSTs the Ferro logout, then navigates to Gitea's sign-out. There is no signed-out page.

### Look

- The palette is hardcoded as custom properties on the root, from base16 Deep Oceanic Next:

  | Token | Value | base16 slot |
  |---|---|---|
  | field | `#001c1f` | base00 |
  | pane | `#002931` | base01 |
  | line | `#003640` | base02 |
  | dim | `#0093a3` | base04 (base03 is too dark to read on base00) |
  | bone | `#d4e1e8` | base05 |
  | glow | `#f2f7f9` | base07 |
  | clay | `#d3464d` | base08 |
  | ochre | `#f3b863` | base0A |
  | green | `#63b784` | base0B |
  | blue | `#568ccf` | base0D |

  There is no Nix option for it.
- The line uses a large monospace font. Narrow screens (under 760px) use one column: the line, the tree zoomed to fit, the answer, the ticker.

## Testing Decisions

- A good test drives the product the way the Operator or the config does, and checks what comes out:
  - keys typed and clicks made, and the DOM, URL and requests that result
  - HTTP in, JSON out
  - a config in, assertion messages out

  Tests do not reach into component state, parser internals or SQL.
- **The browser check** (existing: the built SPA in headless Chromium against a mock API, run as the `question-card` flake check) is rewritten against the new DOM and remains the one seam for all UI behaviour. It keeps every behaviour it covers today:
  - each question-card kind answered, and a stream replayed after reload
  - Run cancel, declined and confirmed
  - Agent unpause, declined and confirmed, with the last unpause shown
  - Escalation links
  - the Conversation list and history
  - the Chat Memory editor (counter, last change, save, over-cap refusal)
  - memory events

  It adds:
  - each command navigating to its URL
  - the unknown-command and did-you-mean lines
  - Tab completion and the double-Tab list
  - history across a reload
  - `[y/N]` declining by default and acting on `y`, and the same confirmation from a click
  - live hinting of the tree
  - the lights' accessible names
  - a Chat Run's id and URL redirecting to its Conversation
  - `--before` paging
  - a 401 navigating to `/auth/login`
  - `logout` navigating to Gitea's sign-out
  - Markdown with raw HTML not injecting elements
- **Rust handler tests** against a throwaway Postgres (existing pattern, cargo unit tier) cover:
  - `title` in both Agent responses
  - `conversation` on Run list rows and Run detail (null for Task Runs)
  - the `issue` filter combined with `repo` and with the `before` cursor
  - `GET /api/questions` returning open questions across more than four Conversations, and leaving out answered ones
- **Nix assertion checks** (existing pattern: a host with extra config, reading the failed assertion messages) cover:
  - an unknown `reportsTo` rejected, naming both Agents
  - a two-Agent cycle and a self-report rejected, naming the cycle
  - a valid tree with `title` set evaluates with no failures
- The command parser and completer module has no seam of its own. The browser check exercises it through the line, which keeps the number of seams down. If the parser grows hard to cover from there, a small pure check of its own can be added later.

## Out of Scope

- A REPL with scrollback, or any command output kept after the next keystroke.
- Shorthand aliases (`#431`, `@maren`, `repo#14` as commands) and bare-word commands.
- A palette option, a light theme, or theming beyond the hardcoded tokens.
- Per-Run cost and tokens in the Runs list.
- Anything Gitea already does: browsing issues, pull requests or repos, and acting on Escalations beyond the count and links.
- Per-light live flares for Runs not open in the pane.
- Fuzzy search or a command palette, and history search (Ctrl-R).
- Trees beyond about 15 Agents laid out other than by horizontal scroll.
- Human names and Titles for this repository's own test Agents (the prototype's names were mock data only).

## Further Notes

- The prototype was never merged. Its branch (`prototype/web-redesign`, `657bb36`) was deleted once this work landed; the tree layout above is the part of it kept here.
- The glossary gained **Title** in this design session. The line, the field and the pane are UI terms, not domain terms, and stay out of the glossary.
- The 6-connection limit is the reason the prototype's per-light flares are not ported. The prototype opened one stream per live Run, which stalls the open pane once about five Runs are live.
- The v1 spec's Web UI implementation section and its astryx pins should be marked as superseded by this spec when the work lands.
