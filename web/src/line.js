// The command line's grammar: line text plus the Ferro's data in, what to do out. No DOM, so nothing here needs a browser to run; the browser
// check drives it through the line. The first word is the command; there are no aliases and no bare-word commands.
//
// parse(line, { agents, runs }) is one of
//   { type: "empty" }                        a blank line: do nothing
//   { type: "go", to, check? }               open `to`; first GET `check.url`, and if there is no such thing print `check.error` instead
//   { type: "print", lines }                 a block for the output area
//   { type: "error", message, suggestion? }  one line for the output area, and a command to offer ("did you mean")
// `agents` are the Agents of `GET /api/agents`, `runs` the latest Runs of `GET /api/runs`.

const ID = /^\d+$/;
const NAME = /^\S+$/;

// `arg` is what the one argument must look like (`optional`: it may be left out); a command without `arg` takes none.
const COMMANDS = {
  home: { about: "who is working, and what needs you", example: "home", go: () => ({ to: "/" }) },
  runs: { about: "the latest Task Runs", example: "runs", go: () => ({ to: "/" }) },
  run: {
    usage: "run <id>", arg: { pattern: ID }, about: "open a Task Run", example: "run 431",
    go: (id) => ({ to: `/runs/${id}`, check: { url: `/api/runs/${id}`, error: `run: no Task Run ${id}` } }),
  },
  agents: { about: "every Agent", example: "agents", go: () => ({ to: "/agents" }) },
  agent: {
    usage: "agent <name>", arg: { pattern: NAME }, about: "open an Agent", example: "agent tomas",
    go: (name) => ({ to: `/agents/${encodeURIComponent(name)}`, check: { url: `/api/agents/${encodeURIComponent(name)}`, error: `agent: no Agent named ${name}` } }),
  },
  chats: { about: "every Conversation, and the Agents to start one with", example: "chats", go: () => ({ to: "/chat" }) },
  chat: {
    usage: "chat <id>", arg: { pattern: ID }, about: "open a Conversation", example: "chat 12",
    go: (id) => ({ to: `/chat/${id}`, check: { url: `/api/conversations/${id}`, error: `chat: no Conversation ${id}` } }),
  },
  help: {
    usage: "help [command]", arg: { pattern: NAME, optional: true }, about: "every command, or one command's usage and an example", example: "help run",
    go: (name) => (name === undefined ? { lines: Object.entries(COMMANDS).map(([c, x]) => `${(x.usage ?? c).padEnd(16)}${x.about}`) } : helpFor(name)),
  },
};

const helpFor = (name) => {
  const c = Object.hasOwn(COMMANDS, name) && COMMANDS[name];
  return c ? { lines: [c.usage ?? name, c.about, `example: ${c.example}`] } : { error: `help: no such command: ${name}` };
};

export function parse(line, ferro) {
  const [word, ...args] = line.trim().split(/\s+/);
  if (!word) return { type: "empty" };
  if (!Object.hasOwn(COMMANDS, word)) return { type: "error", message: `ferro: no such command: ${word}`, suggestion: suggest(word, ferro) };
  const c = COMMANDS[word];
  const [arg] = args;
  if (args.length > (c.arg ? 1 : 0) || (arg === undefined ? c.arg && !c.arg.optional : !c.arg.pattern.test(arg))) return { type: "error", message: `${word}: usage: ${c.usage ?? word}` };
  const r = c.go(arg, ferro);
  return r.error ? { type: "error", message: r.error } : r.lines ? { type: "print", lines: r.lines } : { type: "go", ...r };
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
