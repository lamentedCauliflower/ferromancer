// The command line's grammar: line text plus the Ferro's data in, what to do out. No DOM, so nothing here needs a browser to run; the browser
// check drives it through the line. The first word is the command; there are no aliases and no bare-word commands.
//
// COMMANDS is the one grammar. Parsing, `help`, confirmations, completion and live hinting all read it, so none has a grammar of its own.
// A command or subcommand spec is
//   { about, example, go(args, flags, ferro),   what `help` says, and what to do: print, open a view, or fail
//     args?: [{ name, pattern?, from?, optional?, rest? }],   positionals, in order; `rest`: the raw remainder of the line, flags not looked for
//     flags?: { name: { meta, values? | pattern? | from? } },  `--name value`, anywhere after the command; `meta` is the value as `help` shows it
//     sub?: { verb: spec } }                    `run cancel 431`: the word after the command picks the spec that parses the rest
// A value comes from `values` (a fixed list, checked), `pattern` (checked) or `from`, the Ferro data the completer offers it from and the hinter reads the Agents it names
// from (SOURCES below); `from` alone is not checked, since the list may be stale or short.
//
// parse(line, { agents, runs }) is one of
//   { type: "empty" }                        a blank line: do nothing
//   { type: "go", to, check? }               open `to`; first GET `check.url`, and if there is no such thing print `check.error` instead; `check.then(found)` may
//                                            answer { error } (print it, open nothing) or { to } (open that instead), or nothing (go on)
//   { type: "confirm", confirm, check? }     ask `confirm` on the line (confirm.js); `check` as above, which says whether to ask at all
//   { type: "start", start }                 `startChat(start)` (data.js): a new Conversation with start.agent, start.message sent into it, and open it
//   { type: "logout" }                       POST the Ferro's logout, then go to Gitea's sign-out
//   { type: "print", lines }                 a block for the output area
//   { type: "error", message, suggestion? }  one line for the output area, and a command to offer ("did you mean")
// and each carries `tokens`, the words of the line with their spans: { text, start, end, as, spec? }. `as` is "command", "sub", "flag", "value", "arg" or "rest" for
// what the word was taken for (none for one that was not reached), `spec` the arg or flag spec it fills. They are there even for an error, so a half-typed line can be
// completed and hinted.
//
// complete(line, caret, ferro) is { start, end, words, common }: the word under the caret (its span in the line), what can take its place, and their longest common prefix.
// hint(line, ferro) is the names of the Agents the line names, none when it names nobody.

export const ID = /^\d+$/;
const NAME = /^\S+$/;
export const ITEM = /^(.+)#(\d+)$/; // repo#N
export const STATES = ["starting", "running", "succeeded", "failed", "timed_out", "cancelled", "interrupted"];
export const live = (r) => r.state === "starting" || r.state === "running";
const TRIGGERS = ["issue", "review", "rework", "resolve"];

// Where a value comes from: `words(ferro)` what the completer offers, `hint(value, ferro)` the Agents the value names. Only what the latest 60 Runs and the Agents list hold is known.
// ponytail: so a Run older than the latest 60 is not completed and names no Agent; the lights only know those Runs either.
const taskRuns = ({ runs }) => runs.filter((r) => r.conversation == null);
const agentsWhere = (f) => ({ words: ({ agents }) => agents.filter(f).map((a) => a.name), hint: (v, { agents }) => agents.filter((a) => a.name === v).map((a) => a.name) });
const agentsOf = (f) => (v, ferro) => [...new Set(taskRuns(ferro).filter((r) => f(r, v)).map((r) => r.agent))];
const ofRun = agentsOf((r, v) => String(r.id) === v);
const repos = (ferro) => [...new Set(ferro.runs.map((r) => r.repo).filter(Boolean))];
const SOURCES = {
  agents: agentsWhere(() => true),
  chatable: agentsWhere((a) => a.chatable),
  paused: agentsWhere((a) => a.paused),
  runs: { words: (ferro) => taskRuns(ferro).map((r) => String(r.id)), hint: ofRun },
  live: { words: (ferro) => taskRuns(ferro).filter(live).map((r) => String(r.id)), hint: ofRun },
  repos: { words: repos },
  items: { words: (ferro) => repos(ferro).map((r) => `${r}#`), hint: agentsOf((r, v) => `${r.repo}#${r.issue}` === v) },
  states: { hint: agentsOf((r, v) => r.state === v) },
  commands: { words: () => Object.keys(COMMANDS).sort() },
};

const COMMANDS = {
  home: { about: "who is working, and what needs you", example: "home", go: () => ({ to: "/" }) },
  runs: {
    about: "Task Runs, 60 a page, newest first", example: "runs --agent tomas --state failed",
    flags: {
      agent: { meta: "A", from: "agents" },
      state: { meta: "S", values: STATES, from: "states" },
      repo: { meta: "R", from: "repos" },
      trigger: { meta: "T", values: TRIGGERS },
      item: { meta: "repo#N", pattern: ITEM, from: "items" },
      before: { meta: "ID", pattern: ID },
    },
    go: (_, flags) => {
      const item = flags.item?.match(ITEM);
      return item && flags.repo && flags.repo !== item[1] ? { error: "runs: --repo and --item name different repositories" } : { to: runsLink(flags).to };
    },
  },
  run: {
    args: [{ name: "id", pattern: ID, from: "runs" }], about: "open a Task Run", example: "run 431",
    // A Chat Run is only ever shown as its Conversation.
    go: ([id]) => ({ to: `/runs/${id}`, check: { url: `/api/runs/${id}`, error: `run: no Task Run ${id}`, then: (r) => (r.conversation != null ? { to: `/chat/${r.conversation}` } : undefined) } }),
    sub: {
      cancel: {
        args: [{ name: "id", pattern: ID, from: "live" }], about: "stop a live Task Run, after asking", example: "run cancel 431",
        go: ([id]) => ({
          confirm: cancelConfirm(id),
          check: {
            url: `/api/runs/${id}`, error: `run cancel: no Task Run ${id}`,
            then: (r) => (r.conversation != null ? { error: `run cancel: Run ${id} is a Chat Run, not a Task Run` } : !live(r) ? { error: `run cancel: Task Run ${id} has ended (${r.state.replace("_", " ")})` } : undefined),
          },
        }),
      },
    },
  },
  agents: { about: "every Agent", example: "agents", go: () => ({ to: "/agents" }) },
  agent: {
    args: [{ name: "name", pattern: NAME, from: "agents" }], about: "open an Agent", example: "agent tomas",
    go: ([name]) => ({ to: `/agents/${encodeURIComponent(name)}`, check: { url: `/api/agents/${encodeURIComponent(name)}`, error: `agent: no Agent named ${name}` } }),
    sub: {
      unpause: {
        args: [{ name: "name", pattern: NAME, from: "paused" }], about: "let a paused Agent spend again, after asking", example: "agent unpause tomas",
        go: ([name]) => ({
          confirm: unpauseConfirm(name),
          check: { url: `/api/agents/${encodeURIComponent(name)}`, error: `agent unpause: no Agent named ${name}`, then: (a) => (a.paused ? undefined : { error: `agent unpause: ${name} is not paused` }) },
        }),
      },
    },
  },
  chats: {
    about: "every Conversation, newest first", example: "chats --agent maren", flags: { agent: { meta: "A", from: "agents" } },
    go: (_, flags) => ({ to: flags.agent ? `/chat?agent=${encodeURIComponent(flags.agent)}` : "/chat" }),
  },
  chat: {
    args: [{ name: "name|id", pattern: NAME, from: "chatable" }, { name: "message…", optional: true, rest: true }],
    about: "start a Conversation with an Agent, sending the message if given, or open one by its id", example: "chat maren what broke last night?",
    // A number is a Conversation's id, anything else an Agent's name.
    go: ([who, message]) => !ID.test(who) ? { start: { agent: who, message } }
      : message ? { error: "chat: an id takes no message" }
      : { to: `/chat/${who}`, check: { url: `/api/conversations/${who}`, error: `chat: no Conversation ${who}` } },
  },
  memory: {
    args: [{ name: "name", pattern: NAME, from: "chatable" }], about: "open an Agent's note at its Chat Memory editor", example: "memory maren",
    go: ([name]) => ({
      to: `/agents/${encodeURIComponent(name)}?memory`,
      check: { url: `/api/agents/${encodeURIComponent(name)}`, error: `memory: no Agent named ${name}`, then: (a) => (a.chatable ? undefined : { error: `memory: ${name} is not chatable` }) },
    }),
  },
  logout: {
    about: "sign out of the Ferro and Gitea", example: "logout", go: () => ({ logout: true }),
  },
  help: {
    args: [{ name: "command", pattern: NAME, from: "commands", optional: true }], about: "every command, or one command's usage and an example", example: "help run",
    go: ([name]) => (name === undefined ? { lines: helpAll() } : helpFor(name)),
  },
};

// What the line asks before it stops a Run, for the command and for a pane's cancel control alike. A Chat Run (`chat`) stops mid-turn, and the Conversation goes on:
// its next message starts a new Run on the same session.
export const cancelConfirm = (id, chat = false) => ({
  question: chat ? `cancel Chat Run ${id}? Its processes stop mid-turn; your next message starts a new one. [y/N]` : `cancel Task Run ${id}? Its processes stop; while its item stays assigned, the next sweep starts a fresh one. [y/N]`,
  post: `/api/runs/${id}/cancel`, done: `cancelled ${chat ? "Chat" : "Task"} Run ${id}`, name: "run cancel",
});

// What the line asks before it lets a paused Agent spend again, for the command and for the note's unpause control alike.
export const unpauseConfirm = (name) => ({
  question: `unpause ${name}? It may spend up to its daily cost cap again from now. [y/N]`, post: `/api/agents/${encodeURIComponent(name)}/unpause`, done: `unpaused ${name}`, name: "agent unpause",
});

const own = (o, k) => Object.hasOwn(o, k);
const usage = (name, c) => [name, ...(c.args ?? []).map((a) => (a.optional ? `[${a.name}]` : `<${a.name}>`)), ...Object.entries(c.flags ?? {}).map(([f, s]) => `[--${f} ${s.meta}]`)].join(" ");
const withSubs = ([name, c]) => [[name, c], ...Object.entries(c.sub ?? {}).map(([verb, s]) => [`${name} ${verb}`, s])];
const helpAll = () => {
  const rows = Object.entries(COMMANDS).flatMap(withSubs).map(([name, c]) => [usage(name, c), c.about]);
  return rows.flatMap(([u, about]) => [u, `    ${about}`]); // a column would wrap: the `runs` usage alone is 85 characters
};
const helpFor = (name) => {
  const c = own(COMMANDS, name) && COMMANDS[name];
  return c ? { lines: [...withSubs([name, c]).map(([n, s]) => usage(n, s)), c.about, `example: ${c.example}`] } : { error: `help: no such command: ${name}` };
};

// The URL of the `runs` list with these filters (the flags' own names are its query's, in the table's order), and the command that says the same.
export function runsLink(flags) {
  const q = new URLSearchParams(Object.keys(COMMANDS.runs.flags).filter((f) => flags[f] !== undefined).map((f) => [f, flags[f]]));
  return { to: q.size ? `/runs?${q}` : "/runs", command: ["runs", ...[...q].map(([f, v]) => `--${f} ${v}`)].join(" ") };
}

export function parse(line, ferro) {
  const tokens = [...line.matchAll(/\S+/g)].map((m) => ({ text: m[0], start: m.index, end: m.index + m[0].length }));
  if (!tokens.length) return { type: "empty", tokens };
  if (tokens[0].text.length > 1 && tokens[0].text.startsWith("/")) Object.assign(tokens[0], { text: tokens[0].text.slice(1), start: tokens[0].start + 1 }); // `/help`: a `/` typed from habit, or pasted
  const word = tokens[0].text;
  if (!own(COMMANDS, word)) return { type: "error", tokens, message: `ferro: no such command: ${word}`, suggestion: suggest(word, ferro) };
  tokens[0].as = "command";
  let [spec, name, i] = [COMMANDS[word], word, 1];
  if (tokens[1] && spec.sub && own(spec.sub, tokens[1].text)) {
    [spec, name, i] = [spec.sub[tokens[1].text], `${word} ${tokens[1].text}`, 2];
    tokens[1].as = "sub";
  }
  const fail = (message) => ({ type: "error", tokens, message: `${name}: ${message}` });
  const args = [], flags = {};
  for (; i < tokens.length; i++) {
    const t = tokens[i];
    if (t.text.startsWith("--") && !spec.args?.[args.length]?.rest) { // a message may start with `--`
      const f = t.text.slice(2), s = spec.flags && own(spec.flags, f) && spec.flags[f];
      if (!s) return fail(`unknown flag ${t.text}`);
      [t.as, t.spec] = ["flag", s];
      const v = tokens[++i];
      if (!v || v.text.startsWith("--")) return fail(`${t.text} needs a value`);
      [v.as, v.spec] = ["value", s];
      if (s.values && !s.values.includes(v.text)) return fail(`no such ${f}: ${v.text}`);
      if (s.pattern && !s.pattern.test(v.text)) return fail(`${t.text} must be ${s.meta}`);
      flags[f] = v.text;
      continue;
    }
    const a = spec.args?.[args.length];
    if (!a || (a.pattern && !a.pattern.test(t.text))) return fail(`usage: ${usage(name, spec)}`);
    [t.as, t.spec] = [a.rest ? "rest" : "arg", a];
    if (a.rest) { // the remainder as typed, its flags and spacing included
      tokens.slice(i + 1).forEach((r) => (r.as = "rest"));
      args.push(line.slice(t.start).trimEnd());
      break;
    }
    args.push(t.text);
  }
  if (args.length < (spec.args ?? []).filter((a) => !a.optional).length) return fail(`usage: ${usage(name, spec)}`);
  const r = spec.go(args, flags, ferro);
  return r.error ? { type: "error", tokens, message: r.error } : r.lines ? { type: "print", tokens, lines: r.lines } : { type: r.confirm ? "confirm" : r.start ? "start" : r.logout ? "logout" : "go", tokens, ...r };
}

// The Agent or Run the word names, else the command it is a typo of.
function suggest(word, { agents, runs }) {
  if (agents.some((a) => a.name === word)) return `agent ${word}`;
  if (runs.some((r) => String(r.id) === word)) return `run ${word}`;
  const [near] = Object.keys(COMMANDS).sort((a, b) => distance(word, a) - distance(word, b)); // the sort is stable: a tie goes to the table's order
  return distance(word, near) <= Math.min(2, word.length - 1) ? near : undefined;
}

// Levenshtein distance.
function distance(a, b) {
  let row = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    let diag = row[0];
    row[0] = i;
    for (let j = 1; j <= b.length; j++) {
      const above = row[j];
      row[j] = Math.min(above + 1, row[j - 1] + 1, diag + (a[i - 1] === b[j - 1] ? 0 : 1));
      diag = above;
    }
  }
  return row[b.length];
}

// The word under the caret and what can take its place, read from the tokens of the line before it: the grammar says what comes next (a subcommand, a positional's values,
// a flag not given yet, or the value of the flag just typed). The word is replaced whole, but only its part before the caret says what it must start with.
export function complete(line, caret, ferro) {
  const under = [...line.matchAll(/\S+/g)].find((m) => m.index < caret && caret <= m.index + m[0].length);
  const [start, end] = under ? [under.index, under.index + under[0].length] : [caret, caret];
  const prefix = line.slice(start, caret);
  const { tokens } = parse(line.slice(0, start), ferro);
  const valuesOf = (s) => s.values ?? SOURCES[s.from]?.words?.(ferro) ?? [];
  let words = [];
  const [cmd, second] = tokens, last = tokens.at(-1);
  if (!cmd) words = SOURCES.commands.words();
  else if (cmd.as === "command" && last.as) {
    const sub = second?.as === "sub";
    const spec = sub ? COMMANDS[cmd.text].sub[second.text] : COMMANDS[cmd.text];
    const rest = tokens.slice(sub ? 2 : 1);
    const next = spec.args?.[rest.filter((t) => t.as === "arg").length]; // a flag awaits its value, or the next positional
    if (last.as === "flag") words = valuesOf(last.spec);
    else if (last.as !== "rest" && !next?.rest) {
      const given = rest.filter((t) => t.as === "flag").map((t) => t.text);
      words = [...(tokens.length === 1 ? Object.keys(spec.sub ?? {}) : []), ...(next ? valuesOf(next) : []), ...Object.keys(spec.flags ?? {}).map((f) => `--${f}`).filter((f) => !given.includes(f))];
    }
  }
  words = [...new Set(words.filter((w) => w.startsWith(prefix)))];
  const common = words.reduce((c, w) => { let i = 0; while (i < c.length && c[i] === w[i]) i++; return c.slice(0, i); }, words[0] ?? "");
  return { start, end, words, common };
}

// The names of the Agents the line names: an Agent argument, the Agent of a typed Run id, the Agents with Runs in a typed state or on a typed item (each value's `from`).
export function hint(line, ferro) {
  const { tokens } = parse(line, ferro);
  return [...new Set(tokens.flatMap((t) => (t.as === "arg" || t.as === "value" ? SOURCES[t.spec.from]?.hint?.(t.text, ferro) ?? [] : [])))];
}
