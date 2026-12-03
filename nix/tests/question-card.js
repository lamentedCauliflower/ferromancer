// The built SPA in headless Chromium (argv: chromium, the built web assets) against a mock API. The Conversation pane (ticket command-line-ui/06, replacing the chat page):
// after a reload the live Run is found from the Conversation, its saved transcript is drawn until its stream replays the questions, and each kind of question is answered
// in the pane (keys, click, typed text, Esc); the composer's keys; `chat <name> [message]`, `chat <id>` and `chats [--agent A]`; Markdown, with HTML in it never an element.
// Sign-in and `logout` (ticket command-line-ui/10): a 401 from any API call, a poll or a POST, sends the page to /auth/login; `logout` POSTs /auth/logout, then goes to Gitea's sign-out.
// The shell keys (ticket command-line-ui/09): Tab completes a command, subcommand, flag or value (Agent, state, trigger, repository, live Run id), a second Tab lists the
// candidates as a listbox and further ones walk it; ↑/↓ history, across a reload, capped at 200 and in memory when storage is refused; Ctrl-C and Esc (which also withdraws a
// `[y/N]` and frees the lights the output covered); the `⇥` button on a coarse pointer; the lights the half-typed line names, and the dimming of the rest.
// The Agent note (ticket command-line-ui/07, replacing the Agent page of ticket 44): everything about an Agent beside the tree; `agent unpause` and the note's
// own control ask `[y/N]` on the line (declined by default, never a browser dialog, cleared by a navigation), a not-paused Agent is an error line, and the last
// unpause (who, when) is shown.
// The home note (ticket command-line-ui/08, replacing the home page and header of tickets 45 and 54): who is working on what and for how long, every open question
// across the Conversations, paused and broken Agents, "Nothing needs you."; the lights' need labels ("asks you", "paused", "broken", in that order) and the Escalation
// counts on "you", each a link to its assigned-to-me view in Gitea (ticket 45); the ticker of the last 6 finished Task Runs; the `agents` list.
// The Conversation list and history (ticket 54, now `chats` and the pane): every Conversation, newest first with its title, and opening one shows its session's
// messages and tool calls rendered as the live chat renders them.
// The Chat Memory editor (ticket 58, now in the note): a chatable Agent's memory with its byte counter, "not saved yet" while edited, and when and in which
// Conversation it last changed; a save PUTs the whole text and the last change then names the Operator, and over the cap the counter says so and Save sends
// nothing. `memory <name>` opens the note with the editor focused, and a non-chatable or unknown Agent is an error line.
// A `memory` tool call in a Conversation shows as a Chat Memory event of its own, not as an ordinary tool call.
// The command line over the field (ticket command-line-ui/02): one line in the same place on every view, whose prompt is the URL's path; the
// navigation commands, the unknown-command and did-you-mean lines, a command's own failure, `help`, an empty Enter doing nothing; the tree of
// lights (layout, state from polling, the viewed Agent marked, a click opens it); the old view held until the new one's data is in; the narrow
// single column; the palette.
// The Task Run pane (ticket command-line-ui/05, replacing the Run page and its cancel checks of ticket 42): live and finished Runs and an expired transcript, the
// stream (only the open Run's, and only its Agent's light flares), a Chat Run going to its Conversation by command and by URL, `run cancel` (declined by default
// and by any other answer, acted on with `y`, refused for a finished Run) and the pane's cancel control asking on the line, never with confirm().
// The Task Run lists (ticket command-line-ui/04): `runs` and each flag, in any order, the error lines, the heading in words, the 60-a-page paging, an item older
// than the latest 60, no Chat Run, the URL holding the filters (a reload reopens the list, and a command from a filtered list unfilters it).
const http = require("http"), fs = require("fs"), os = require("os"), path = require("path"), assert = require("assert"), { spawn } = require("child_process");
const [chromium, dist] = process.argv.slice(2);
const q = (id, kind, title, options = [], answer = null) => ({ type: "question", id, kind, title, options, answer });
const items = [
  q("q1", "choice", "Which colour?", ["red", "blue"]), q("q2", "confirm", "Sure?"), q("q3", "text", "Your name?"),
  q("q4", "confirm", "Already done?", [], { confirmed: false }), q("q5", "choice", "Skip this?", ["a"]), q("q6", "choice", "Pick one", ["x", "y"]),
];
const history = [
  { type: "message", role: "user", text: "earlier hello" },
  { type: "message", role: "assistant", text: "earlier reply" },
  { type: "tool_call", id: "c1", name: "bash", args: { command: "id" }, result: "root\n", is_error: false },
  { type: "tool_call", id: "c2", name: "memory", args: { content: "# Notes\ntabs, not spaces" }, result: "Memory saved.", is_error: false },
];
// Chat Memory (ticket 58): the mock's file for the chatable Agent "boss", and every PUT it receives.
const memContent = "# Notes\ntabs, not spaces";
let memDelay = 0; // ms the memory GET waits to answer
let memory = { content: memContent, max_bytes: 16384, last_change: { at: 1767225600, conversation: 2, actor: null } };
const memPuts = [];
const posts = {}; // question id to the bodies posted for it
const cancels = [], cancelAt = []; // every POST to a Run's cancel URL, and when
let broken = false; // the lists answer 500 while it is set; Run 14 and Conversation 5 always do (ticket command-line-ui/06a)
let slowStart = 0, cost8 = null; // ms a POST /api/conversations waits to answer; Run 8's cost, which the Run's poll has to show
let lapsed = null; // the method whose API calls answer 401, as a session that has expired does
const left = []; // every request for the Gitea login, the Ferro's logout and Gitea's sign-out, in order (ticket command-line-ui/10)
let lastLogin = null; // the last URL the Gitea login was asked for at, with its `next`
let holdAgents = false, leaveDelay = 0; const heldAgents = []; // /api/agents left open while holdAgents is set; ms Gitea's sign-out takes to answer, as through the proxy (ticket command-line-ui/11a)
const evil = []; // every request for the image an Agent's Markdown names
// The Task Run pane (ticket command-line-ui/05). Runs 8 and 13 are live until cancelled (by `run cancel` and by the pane's control), 9 is finished with a
// transcript, 10 has an expired one, 20 is a Chat Run of Conversation 1. `paneRuns` puts Run 8 in the latest Runs, so dev's light is lit until it is cancelled.
let paneRuns = false, run9Chat = false;
const runState = { 8: "running", 13: "running" };
const eventRequests = [], openStreams = new Set(), streamsOf = { 8: [], 13: [] }, listPolls = []; // every /events request, the open ones, and each live Run's
const tool = (id, command, result, is_error = false) => ({ type: "tool_call", id, name: "bash", args: { command }, result, is_error });
const say = (role, text) => ({ type: "message", role, text });
// The Conversations (ticket command-line-ui/06): 1 has a live Chat Run (7), whose saved transcript is only its first question until the stream replays them all;
// 2 and 3 have none. A Conversation started on the line is added (41...), and each message sent starts a Chat Run (51...) or goes to the one it has.
const conversation = (id, agent, title, updated_at, run, history) => ({ id, agent, title, created_at: "2026-01-01T00:00:00Z", updated_at, run, history });
const convs = {
  1: conversation(1, "dev", "earlier hello", "2026-01-02T00:00:00Z", 7, history),
  2: conversation(2, "dev", "an older question", "2026-01-01T00:00:00Z", null, [say("user", "an older question"), say("assistant", "an older answer")]),
  3: conversation(3, "boss", null, "2025-12-31T00:00:00Z", null, []),
};
const chatRuns = { 7: { conv: 1, items, saved: [items[0]] } }, chatStreams = {};
const chatEmit = (run, index, item) => (chatStreams[run] ?? []).filter((r) => !r.destroyed).forEach((r) => r.write(`event: item\nid: ${index + 1}\ndata: ${JSON.stringify({ index, item })}\n\n`));
const markdown = () => `**bold** text\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- a\n\n1. b\n\n---\n\n<img src=x onerror="window.pwned=1">\n\n<script>window.pwned=2</script>\n\n[x](javascript:window.pwned=3)\n\n![the pic](http://127.0.0.1:${server.address().port}/evil?q=SECRET)`;
const replyTo = (t) => (t.includes("markdown") ? [say("assistant", markdown())] : t.includes("slow") ? [say("assistant", "On it."), tool("s1", "sleep 9", null)] : [say("assistant", "Hello back.")]);
const created = [], messages = []; // the Agents Conversations were started with, and every message sent
let streamDelay = 0; // ms a Chat Run's stream waits to replay
const lines8 = Array.from({ length: 8 }, (_, i) => `line ${i + 1}`).join("\n");
const streamed8 = [say("user", "fix the bug in x"), say("assistant", "Reading the code."), tool("t1", "ls", null)]; // what Run 8's stream says on connect
const emit = (id, index, item) => streamsOf[id].filter((r) => openStreams.has(r)).forEach((r) => r.write(`event: item\nid: ${index + 1}\ndata: ${JSON.stringify({ index, item })}\n\n`));
const detail = (id, state) => ({ id, agent: "dev", state, trigger: "issue", repo: "ferro/r", issue: 1, started_at: "2026-01-01T00:00:00Z", ended_at: state === "running" ? null : "2026-01-01T00:01:00Z", exit_reason: null, conversation: null, item_url: "http://x/i", tokens: null, cost: null, transcript: [], transcript_expired: false, retention_days: 30 });
const unpauses = []; // every POST to an Agent's unpause URL
let paused = true; // the mock Agent "pa"'s pause, which the unpause POST lifts
const agent = (name, p, last) => ({ name, role: "implementer", description: "d", reports_to: null, model: "m", chatable: false, healthy: true, reason: null, paused: p, paused_until: p ? "2099-01-01T00:00:00Z" : null, limits: { daily_cost_cap: 1, run_timeout: 60, max_concurrent_runs: null }, spent_today: 2, cap_spent: last ? 0 : 2, last_unpause: last, runs: [{ ...row(31, name, "failed", "issue"), conversation: null }] }); // the API lists the Agent's Task Runs only
const expired = { ...detail(10, "succeeded"), exit_reason: "completed", transcript: null, transcript_expired: true, retention_days: 45 };
const liveRun = (id) => ({ ...detail(id, runState[id]), cost: id === 8 ? cost8 : null, exit_reason: runState[id] === "cancelled" ? "cancelled by the Operator" : null, transcript: [say("user", "the saved prompt")] });
const run9 = () => ({ ...detail(9, "succeeded"), exit_reason: "completed", cost: 0.0123, conversation: run9Chat ? 1 : null, transcript: [say("user", "fix the bug in x"), say("assistant", "**Fixed** it.\nSecond line\n\n<img src=x onerror=\"window.pwned=4\">"), tool("t1", "ls", "a\nb"), tool("t2", "make", lines8), tool("t3", "false", "boom", true), tool("t4", "sleep 9", null)] });
const chatRun = { ...detail(20, "running"), trigger: "chat", repo: null, issue: null, item_url: null, conversation: 1 };
// The command line (ticket command-line-ui/02): the Agents as the tree draws them (boss over nap, sick, dev and pa; ok under "you"), the latest Runs
// (boss has a live one until `liveBoss` is cleared), and a slow Agent page (`slowOk` ms) for the old-view-held check.
let liveBoss = true, slowOk = 0, slowList = false, bigTree = false;
// The home note (ticket command-line-ui/08): the open questions the API lists (`asked`), the Escalation counts, a calm Ferro (every Agent healthy and unpaused), and the
// Runs (live, or finished) added to the latest ones.
let asks = [], esc = { issues: 2, pulls: 1 }, calm = false, extraRuns = [];
let holdEsc = false, escRequests = 0; const heldEsc = []; // a Gitea that does not answer: /api/escalations is left open (and counted) while holdEsc is set
const asked = (id, conversation, agent, title) => ({ run: 7, id, kind: "confirm", title, options: [], conversation, agent });
const summary = (name, role, reports_to, extra = {}) => ({ ...agent(name, false, null), role, reports_to, ...extra });
// bigTree: the 15 Agents the layout is for: boss over three leads, each over four implementers.
const bigList = () => [summary("boss", "owner", null), ...[1, 2, 3].flatMap((l) => [summary(`lead${l}`, "planner", "boss"), ...[1, 2, 3, 4].map((i) => summary(`dev${l}${i}`, "implementer", `lead${l}`))])];
const agentList = () => bigTree ? bigList() : calm ? baseList().map((a) => ({ ...a, paused: false, paused_until: null, healthy: true, reason: null })) : baseList();
const baseList = () => [
  summary("boss", "owner", null, { chatable: true, title: "Lead planner" }), summary("dev", "implementer", "boss", { chatable: true, model: "acme/mk1" }), summary("pa", "reviewer", "boss", { paused: paused, paused_until: paused ? "2099-01-01T00:00:00Z" : null }),
  summary("nap", "planner", "boss", { paused: true, paused_until: "2099-01-01T00:00:00Z" }), summary("sick", "planner", "boss", { healthy: false, reason: "no key" }), summary("ok", "implementer", null),
  summary("constructor", "implementer", "ok"), summary("valueOf", "implementer", "constructor"), // names like Object.prototype's members are valid Agent names, as a leaf and as a manager
];
const row = (id, agent, state, trigger) => ({ id, agent, state, trigger, conversation: null, repo: "ferro/r", issue: id, started_at: "2026-01-01T00:00:00Z", ended_at: ["running", "starting"].includes(state) ? null : "2026-01-01T00:01:00Z" });
const runList = () => ({ runs: [row(11, "boss", liveBoss ? "running" : "succeeded", "issue"), row(12, "dev", "failed", "issue"), ...(paneRuns && runState[8] === "running" ? [row(8, "dev", "running", "issue")] : []), ...extraRuns], next: null });
// The Task Runs of the lists (ticket command-line-ui/04): 130 of them, and a Chat Run (200) that `task=true` leaves out. Ferro/r#14 is the item whose Runs lie
// beyond the latest 60 (125, 70 and 3), and every request of a list is recorded.
const taskRun = (id) => {
  const item = [3, 70, 125].includes(id) ? ["ferro/r", 14] : [id % 5 ? "ferro/r" : "ferro/s", 1 + id % 7];
  return { id, agent: id % 2 ? "boss" : "dev", state: ["failed", "succeeded", "cancelled"][id % 3], trigger: ["issue", "review", "rework", "issue"][id % 4], repo: item[0], issue: item[1], conversation: null, started_at: "2026-01-01T00:00:00Z", ended_at: "2026-01-01T00:01:00Z" };
};
const everyRun = [{ ...taskRun(200), trigger: "chat", conversation: 1 }, ...Array.from({ length: 130 }, (_, i) => taskRun(130 - i))];
const listRequests = [];
const taskPage = (url) => {
  const p = new URL(url, "http://x").searchParams;
  listRequests.push(url);
  const hit = everyRun.filter((r) => (!p.get("task") || !r.conversation) && ["agent", "state", "repo", "trigger"].every((k) => !p.get(k) || r[k] === p.get(k)) && (!p.get("issue") || r.issue === +p.get("issue")) && (!p.get("before") || r.id < +p.get("before")));
  const runs = hit.slice(0, +p.get("limit"));
  return { runs, next: hit.length > runs.length ? runs.at(-1).id : null };
};
const server = http.createServer((req, res) => {
  let body = "";
  req.on("data", d => (body += d));
  req.on("end", () => {
    const [, , , , , qid] = req.url.split("/");
    if (req.url.endsWith("/events")) eventRequests.push(req.url);
    if (lapsed === req.method && req.url.startsWith("/api/")) return res.writeHead(401).end();
    if (["/auth/login", "/auth/logout", "/gitea/user/logout"].includes(req.url.split("?")[0])) return left.push(`${req.method} ${req.url.split("?")[0]}`), (lastLogin = req.url), setTimeout(() => res.writeHead(req.method === "POST" ? 204 : 200, { "content-type": "text/html" }).end("<title>elsewhere</title>"), req.url === "/gitea/user/logout" ? leaveDelay : 0);
    if (req.url.startsWith("/evil")) return evil.push(req.url), res.writeHead(404).end();
    if (req.url === "/api/runs/14" || req.url === "/api/conversations/5" || (broken && (req.url === "/api/conversations" || req.url === "/api/questions" || (req.url.startsWith("/api/runs?") && req.url.includes("task=true"))))) return res.writeHead(500).end("boom");
    if (req.url === "/api/runs?limit=60") listPolls.push(Date.now());
    const [conv, sent, chat] = [req.url.match(/^\/api\/conversations\/(\d+)$/), req.url.match(/^\/api\/conversations\/(\d+)\/messages$/), req.url.match(/^\/api\/runs\/(\d+)(\/events)?$/)];
    if (req.url === "/api/conversations" && req.method === "GET") return res.end(JSON.stringify(Object.values(convs).sort((a, b) => b.updated_at.localeCompare(a.updated_at)).map(({ run, history, ...c }) => c)));
    if (req.url === "/api/conversations") { // start one: only boss and dev are chatable
      const a = JSON.parse(body).agent;
      created.push(a);
      if (a === "nobody") return res.writeHead(404).end("no Agent named nobody");
      if (!["boss", "dev"].includes(a)) return res.writeHead(422).end(`${a} is not chatable`);
      const id = Math.max(40, ...Object.keys(convs)) + 1;
      convs[id] = conversation(id, a, null, new Date().toISOString(), null, []);
      return setTimeout(() => res.writeHead(201).end(JSON.stringify({ id, agent: a })), slowStart);
    }
    if (conv) return convs[conv[1]] ? res.end(JSON.stringify(convs[conv[1]])) : res.writeHead(404).end(`no Conversation ${conv[1]}`);
    if (sent) { // a message goes to the Conversation's live Chat Run, or starts one
      const [id, text] = [+sent[1], JSON.parse(body).text], c = convs[id];
      messages.push({ conv: id, text });
      c.title ??= text;
      if (c.run == null) chatRuns[c.run = 50 + messages.length] = { conv: id, items: [] };
      const r = chatRuns[c.run], at = r.items.length;
      r.items.push(say("user", text), ...replyTo(text));
      r.items.slice(at).forEach((it, i) => chatEmit(c.run, at + i, it));
      return res.writeHead(202).end(JSON.stringify({ run: c.run }));
    }
    if (chat && chatRuns[chat[1]]) {
      const [id, r] = [+chat[1], chatRuns[chat[1]]];
      if (!chat[2]) return res.end(JSON.stringify({ ...detail(id, r.state ?? "running"), trigger: "chat", repo: null, issue: null, item_url: null, conversation: r.conv, tokens: 1500, cost: 0.0123, transcript: r.saved ?? r.items }));
      res.writeHead(200, { "content-type": "text/event-stream" });
      (chatStreams[id] ??= []).push(res);
      return setTimeout(() => r.items.forEach((item, index) => chatEmit(id, index, item)), streamDelay); // left open, like a live Run
    }
    if (req.url === "/api/agents" && slowList) return setTimeout(() => res.end(JSON.stringify(agentList())), 1500);
    if (req.url === "/api/agents") return holdAgents ? heldAgents.push(res) : res.end(JSON.stringify(agentList()));
    if (req.url === "/api/agents/nobody") return res.writeHead(404).end("no such Agent");
    if (req.url.startsWith("/api/runs?") && req.url.includes("task=true")) return res.end(JSON.stringify(taskPage(req.url)));
    if (req.url === "/api/runs" || req.url.startsWith("/api/runs?")) return res.end(JSON.stringify(runList()));
    if (req.url === "/api/runs/9999") return res.writeHead(404).end("no such Run");
    if (req.url === "/api/runs/99999999999999999999999") return res.writeHead(400).end("invalid id"); // the API's Path<i64> refuses it
    if (req.url === "/api/agents/ok" && slowOk) return setTimeout(() => res.end(JSON.stringify(agent("ok", false, null))), slowOk);
    if (req.url === "/api/escalations") return escRequests++, holdEsc ? heldEsc.push(res) : res.end(JSON.stringify(esc));
    if (req.url === "/api/questions") return res.end(JSON.stringify(asks));
    if (req.url === "/api/runs/10") return res.end(JSON.stringify(expired));
    if (req.url === "/api/runs/9") return res.end(JSON.stringify(run9()));
    if (req.url === "/api/runs/20") return res.end(JSON.stringify(chatRun));
    if (req.url === "/api/runs/8" || req.url === "/api/runs/13") return res.end(JSON.stringify(liveRun(+req.url.split("/")[3])));
    if (req.url === "/api/runs/8/events" || req.url === "/api/runs/13/events") {
      const id = +req.url.split("/")[3];
      res.writeHead(200, { "content-type": "text/event-stream" });
      openStreams.add(res), streamsOf[id].push(res), res.on("close", () => openStreams.delete(res));
      return (id === 8 ? streamed8 : []).forEach((item, index) => emit(id, index, item)); // left open, like a live Run
    }
    if (req.url === "/api/agents/pa") return res.end(JSON.stringify(agent("pa", paused, paused ? null : { by: "op", at: "2026-01-01T00:00:00Z" })));
    if (req.url === "/api/agents/ok") return res.end(JSON.stringify(agent("ok", false, null)));
    if (req.url === "/api/agents/boss") return res.end(JSON.stringify({ ...agent("boss", false, null), chatable: true, title: "Lead planner" }));
    if (req.url === "/api/agents/sick") return res.end(JSON.stringify({ ...agent("sick", false, null), healthy: false, reason: "no key" }));
    if (req.url === "/api/agents/boss/memory" && req.method === "GET") return setTimeout(() => res.end(JSON.stringify(memory)), memDelay);
    if (req.url === "/api/agents/boss/memory" && req.method === "PUT") {
      const given = JSON.parse(body);
      memPuts.push(given);
      memory = { content: given.content, max_bytes: 16384, last_change: { at: 1767312000, conversation: null, actor: "op" } };
      return res.writeHead(204).end();
    }
    if (req.method === "POST" && req.url === "/api/agents/pa/unpause") {
      unpauses.push(req.url);
      paused = false;
      return res.writeHead(204).end();
    }
    if (req.method === "POST" && /^\/api\/runs\/(8|13)\/cancel$/.test(req.url)) {
      const id = +req.url.split("/")[3];
      cancels.push(req.url), cancelAt.push(Date.now());
      runState[id] = "cancelled";
      if (id === 13) streamsOf[13].filter((r) => openStreams.has(r)).forEach((r) => r.write("event: end\ndata: cancelled\n\n")); // 13's stream ends, 8's stays open: the page has to ask again
      return res.end(JSON.stringify({ state: "cancelled" }));
    }
    const chatCancel = req.method === "POST" && req.url.match(/^\/api\/runs\/(\d+)\/cancel$/);
    if (chatCancel && chatRuns[chatCancel[1]]) { // a Chat Run: it ends, its stream with it, and its Conversation has no live Run
      const [id, r] = [+chatCancel[1], chatRuns[chatCancel[1]]];
      cancels.push(req.url);
      r.state = "cancelled", convs[r.conv].run = null;
      (chatStreams[id] ?? []).filter((s) => !s.destroyed).forEach((s) => s.end("event: end\ndata: cancelled\n\n"));
      return res.end(JSON.stringify({ state: "cancelled" }));
    }
    if (req.method === "POST") {
      (posts[qid] ??= []).push(JSON.parse(body));
      return res.writeHead(qid === "q2" ? 409 : 204).end();
    }
    const file = path.join(dist, req.url.split("?")[0]);
    const found = fs.existsSync(file) && fs.statSync(file).isFile();
    res.writeHead(200, { "content-type": found ? { ".js": "text/javascript", ".css": "text/css" }[path.extname(file)] ?? "text/html" : "text/html" });
    res.end(fs.readFileSync(found ? file : path.join(dist, "index.html")));
  });
});

let proc;
process.on("unhandledRejection", e => (console.error(e), proc?.kill(), process.exit(1)));
setTimeout(() => (console.error("timeout"), proc?.kill(), process.exit(1)), 150000);
const disabled = b => `(${b}.disabled || ${b}.getAttribute("aria-disabled") === "true")`;
const sleep = ms => new Promise(r => setTimeout(r, ms));
server.listen(0, "127.0.0.1", async () => {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "chrome-"));
  proc = spawn(chromium, ["--headless", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage", `--user-data-dir=${profile}`, "--remote-debugging-port=0", "about:blank"], { env: { ...process.env, HOME: profile } });
  const port = await new Promise(resolve => proc.stderr.on("data", d => /ws:\/\/127\.0\.0\.1:(\d+)\//.test(d) && resolve(RegExp.$1)));
  const [page] = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter(t => t.type === "page");
  const ws = new WebSocket(page.webSocketDebuggerUrl), pending = {};
  let n = 0;
  ws.onmessage = m => { const r = JSON.parse(m.data); pending[r.id]?.(r); };
  await new Promise(r => (ws.onopen = r));
  const cdp = (method, params) => new Promise(r => { pending[++n] = r; ws.send(JSON.stringify({ id: n, method, params })); });
  const ev = async expression => {
    const { result } = await cdp("Runtime.evaluate", { expression, returnByValue: true });
    assert(!result.exceptionDetails, JSON.stringify(result));
    return result.result.value;
  };
  const until = async (expression, what) => {
    for (let i = 0; i < 200; i++) { if (await ev(expression)) return; await sleep(100); }  // the sleep is per poll: 200 polls back to back gave the page no time under load
    assert.fail(`timed out waiting for ${what}: ${await ev("document.body.innerText")}`);
  };
  const text = (t) => until(`document.body?.innerText.includes(${JSON.stringify(t)})`, t);
  // The card whose title is `t`: the nearest ancestor of that text that holds a button.
  const card = t => `(() => { let e = [...document.querySelectorAll("*")].find(x => !x.children.length && x.textContent === ${JSON.stringify(t)}); while (e && !e.querySelector("button")) e = e.parentElement; return e; })()`;
  const button = (t, label) => `[...${card(t)}.querySelectorAll("button")].find(b => b.textContent === ${JSON.stringify(label)})`;
  const click = async (t, label) => (await until(`${button(t, label)} && !${disabled(button(t, label))}`, `${label} on ${t}`), ev(`${button(t, label)}.click()`));

  // A confirm() blocks the page until the dialog is answered: record it, and decline. The line asks everything, so there are none.
  const dialogs = [];
  ws.addEventListener("message", m => { const r = JSON.parse(m.data); if (r.method === "Page.javascriptDialogOpening") { dialogs.push(r.params.message); cdp("Page.handleJavaScriptDialog", { accept: false }); } });
  const noDialogs = () => assert.strictEqual(dialogs.length, 0, "no browser confirm()");
  await cdp("Page.enable", {});
  // The command line over the field (ticket command-line-ui/02).
  const base = `http://127.0.0.1:${server.address().port}`;
  const open = async (p) => (await cdp("Page.navigate", { url: base + p }), await text(`ferro:${p}$`));
  const LINE = `input[aria-label="Command line"]`;
  const light = (name) => `a[aria-label^="${name},"]`;
  const rect = (sel) => ev(`(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()`);
  const key = async (k, extra = {}) => { await cdp("Input.dispatchKeyEvent", { type: "keyDown", key: k, ...extra }); await cdp("Input.dispatchKeyEvent", { type: "keyUp", key: k }); };
  const enter = () => key("Enter", { code: "Enter", windowsVirtualKeyCode: 13, text: "\r" });
  // Typed key by key, over whatever the line holds, as the Operator would.
  const typed = async (s) => { await ev(`(() => { const l = document.querySelector(${JSON.stringify(LINE)}); l.focus(); l.select(); })()`); for (const c of s) await key(c, { text: c }); };
  const submit = async (s) => (await typed(s), await enter());
  const output = () => ev(`document.querySelector("output")?.innerText ?? ""`);
  const lineValue = () => ev(`document.querySelector(${JSON.stringify(LINE)}).value`);
  const pathname = () => ev("location.pathname");
  const outputHas = (t) => until(`document.querySelector("output")?.innerText.includes(${JSON.stringify(t)})`, `${t} in the output area`);

  const composerText = () => ev(`document.querySelector(".pi textarea").value`);
  const paneText = () => ev(`document.querySelector(".pi")?.innerText ?? ""`);
  const paneIn = (t) => until(`document.querySelector(".pi")?.innerText.includes(${JSON.stringify(t)})`, `${t} in the pane`);
  const footer = () => ev(`[...document.querySelectorAll(".pi-footer-row span")].map((s) => s.innerText)`);
  const flaring = () => ev(`Object.fromEntries([...document.querySelectorAll("a.node")].map((a) => [a.getAttribute("aria-label").split(",")[0], a.querySelector(".dot").getAnimations().length]))`);
  const background = (sel) => ev(`getComputedStyle(document.querySelector(${JSON.stringify(sel)})).backgroundColor`);

  // `chats` (ticket command-line-ui/06, replacing the Conversation list of ticket 54): the most recently used first, each with its Agent and its title ("nothing yet"
  // for none), each a link; `--agent` narrows it.
  const chatRows = () => ev(`[...document.querySelectorAll(".chats a.run")].map((a) => [a.getAttribute("href"), a.querySelector(".agent").innerText, a.querySelector(".item").innerText])`);
  const chatList = async (command, search, title, n) => {
    await submit(command);
    await until(`location.pathname === "/chat" && location.search === ${JSON.stringify(search)} && document.querySelector(".chats h1")?.innerText === ${JSON.stringify(title)} && document.querySelectorAll(".chats a.run, .chats p").length === ${n}`, `${command} to ${search} titled ${title}`);
    return chatRows();
  };
  // A failed request says so in place of "Loading…" (ticket command-line-ui/06a), in each of the four views.
  broken = true;
  for (const [p, error] of [["/chat", "Could not load Conversations: 500 boom"], ["/runs", "Could not load Task Runs: 500 boom"], ["/", "Could not load the home note: 500 boom"], ["/runs/14", "Could not load Task Run: 500 boom"], ["/chat/5", "Could not load Conversation: 500 boom"]]) {
    await open(p);
    await text(error);
    assert(!(await ev("document.body.innerText")).includes("Loading…"), `${p}: no Loading… beside the error`);
    assert(!(await ev("document.body.innerText")).includes("Nothing needs you."), `${p}: no claim that nothing needs the Operator when it is not known`);
  }
  broken = false;
  await open("/chat");
  await until(`document.querySelectorAll(".chats a.run").length === 3`, "the Conversations");
  assert.strictEqual(await ev(`document.querySelector(".chats h1").innerText`), "Conversations");
  const all3 = [["/chat/1", "dev", "earlier hello"], ["/chat/2", "dev", "an older question"], ["/chat/3", "boss", "nothing yet"]];
  assert.deepStrictEqual(await chatRows(), all3);
  assert.deepStrictEqual(await chatList("chats --agent boss", "?agent=boss", "Conversations with boss", 1), [all3[2]]);
  assert.deepStrictEqual(await chatList("chats --agent nobody", "?agent=nobody", "Conversations with nobody", 1), []);
  assert.strictEqual(await ev(`document.querySelector(".chats p").innerText`), "No Conversations.");
  assert.deepStrictEqual(await chatList("chats", "", "Conversations", 3), all3);
  await ev(`document.querySelector('.chats a[href="/chat/2"]').click()`);
  await until(`location.pathname === "/chat/2" && document.activeElement === document.querySelector(".pi textarea")`, "a click on a Conversation, its composer focused"); // typing before it is would go into it
  // `close` goes back to the list the pane was opened from, filters and all, and to the plain list when there was none (a fresh load).
  await chatList("chats --agent boss", "?agent=boss", "Conversations with boss", 1);
  await ev(`document.querySelector('.chats a[href="/chat/3"]').click()`);
  await until(`location.pathname === "/chat/3" && !!document.querySelector(".pi-close")`, "Conversation 3 from the filtered list");
  await ev(`document.querySelector(".pi-close").click()`);
  await until(`location.pathname === "/chat" && location.search === "?agent=boss" && document.querySelector(".chats h1")?.innerText === "Conversations with boss"`, "close to the filtered Conversations");
  await open("/chat/3");
  await ev(`document.querySelector(".pi-close").click()`);
  await until(`location.pathname === "/chat" && location.search === "" && document.querySelector(".chats h1")?.innerText === "Conversations"`, "close from a fresh load to the plain Conversations");
  await submit("runs --agent boss --state failed");
  await until(`!!document.querySelector('a.run[href="/runs/9"]')`, "the filtered Task Runs");
  const filtered = await ev("location.search");
  await ev(`document.querySelector('a.run[href="/runs/9"]').click()`);
  await until(`location.pathname === "/runs/9" && !!document.querySelector(".pi-close")`, "Run 9 from the filtered list");
  await ev(`document.querySelector(".pi-close").click()`);
  await until(`location.pathname === "/runs" && location.search === ${JSON.stringify(filtered)} && document.querySelector(".runs h1")?.innerText === "Task Runs by boss, in state failed"`, "close to the filtered Task Runs");

  // The Conversation pane (ticket 06). Conversation 1 has a live Chat Run (7) whose stream replays its questions 1.5 s after the page opens: until then the pane draws
  // the history (the session file) and the Run's saved transcript, so a live Conversation never opens empty. It is a fresh page load each time, as after a reload.
  streamDelay = 1500;
  await open("/chat/1");
  for (const t of ["earlier hello", "earlier reply", "Which colour?"]) await paneIn(t);
  assert(!(await paneText()).includes("Sure?"), "the stream has not replayed yet");
  // A question waiting when the Conversation opens has the focus; one that arrives while the Operator writes in the composer does not take it.
  assert.strictEqual(await ev(`document.activeElement.closest(".pi-ask")?.getAttribute("aria-label")`), "Which colour?", "the waiting question has the focus");
  await ev(`document.querySelector(".pi textarea").focus()`);
  for (const c of "dra") await key(c, { text: c });
  // The header: the Agent with its Role, the Conversation, when it started; and `close`, back to the Conversations.
  assert.strictEqual(await ev(`document.querySelector(".pi-start span").innerText`), "dev, implementer · Conversation 1 · started 2026-01-01 00:00 UTC");
  assert.strictEqual(await ev(`document.querySelector(".pi-start a.pi-close").getAttribute("href")`), "/chat");
  // The Operator's message on a block and the Agent's as Markdown; a tool call is a box with its output; a Chat Memory update is an event of its own, not a box.
  assert.strictEqual(await ev(`document.querySelector(".pi-user").innerText`), "earlier hello");
  assert.strictEqual(await ev(`document.querySelector(".pi-asst").textContent`), "earlier reply");
  assert.strictEqual(await background(".pi-user") !== "rgba(0, 0, 0, 0)" && await background(".pi-asst"), "rgba(0, 0, 0, 0)", "the Operator's message sits on a block, the Agent's does not");
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".pi-tool")].map((t) => t.querySelector(".pi-tool-title").innerText + "|" + t.querySelector(".pi-out").innerText)`), ["$ id|root"]);
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".pi-memory")].map((e) => e.innerText)`), ["Chat Memory updated Memory saved."]);
  // The stream replays the Run's questions: each is drawn, and only that Conversation's Agent's light flares for them.
  await paneIn("Sure?");
  assert.deepStrictEqual([await ev(`document.activeElement === document.querySelector(".pi textarea")`), await composerText(), Object.keys(posts)], [true, "dra", []], "a question arriving takes neither the focus nor the typed text");
  for (let i = 0; i < 3; i++) await key("Backspace", { code: "Backspace", windowsVirtualKeyCode: 8 });
  await until(`document.querySelector(".pi textarea").value === ""`, "the draft cleared");
  await until(`document.querySelector('a[aria-label^="dev,"] .dot').getAnimations().length > 0`, "dev's light flaring");
  assert.deepStrictEqual(Object.entries(await flaring()).filter(([, n]) => n).map(([a]) => a), ["dev"], "only the Conversation's Agent flares");
  streamDelay = 0;
  // The footer: the Agent is here, with what the Run has used since it joined, and the model.
  assert.deepStrictEqual(await footer(), ["dev is here · 1.5k tokens · $0.01 since it joined", "acme/mk1"]);
  // ask_operator. A question the stream says is answered is read-only: no selector, the answer shown.
  const ask = (t) => `[...document.querySelectorAll(".pi-ask")].find((e) => e.querySelector(".pi-ask-title").textContent === ${JSON.stringify(t)})`;
  const answeredAs = (t) => ev(`[...document.querySelectorAll(".pi-custom")].map((e) => e.innerText).find((x) => x.startsWith("asked ${t}"))`);
  const answered = (t, a) => until(`[...document.querySelectorAll(".pi-custom")].some((e) => e.innerText === ${JSON.stringify(`asked ${t} → ${a}`)})`, `${t} answered ${a}`);
  assert.strictEqual(await answeredAs("Already done?"), "asked Already done? → No");
  assert.strictEqual(await ev(`!!${ask("Already done?")}`), false);
  // A choice: ↑/↓ move the → (through the options to Cancel, and stop at the ends), Enter answers with the chosen option.
  const arrow = (k, code) => key(k, { code: k, windowsVirtualKeyCode: code });
  const chosen = (t) => ev(`${ask(t)}.querySelector(".pi-opt.on").innerText.trim()`);
  await ev(`${ask("Which colour?")}.focus()`);
  assert.strictEqual(await chosen("Which colour?"), "→ red");
  await arrow("ArrowDown", 40); await arrow("ArrowDown", 40); await arrow("ArrowDown", 40); await arrow("ArrowDown", 40);
  assert.strictEqual(await chosen("Which colour?"), "→ Cancel");
  await arrow("ArrowUp", 38);
  assert.strictEqual(await chosen("Which colour?"), "→ blue");
  await arrow("ArrowUp", 38);
  assert.strictEqual(await chosen("Which colour?"), "→ red");
  await arrow("ArrowDown", 40);
  await enter();
  await answered("Which colour?", "blue");
  assert.deepStrictEqual(posts.q1, [{ value: "blue" }]);
  // A click answers too (a confirm's Yes); a 409 says so and leaves the question closed, the keys with it.
  await ev(`[...${ask("Sure?")}.querySelectorAll(".pi-opt")].find((o) => o.innerText.includes("Yes")).click()`);
  await until(`${ask("Sure?")}.innerText.includes("Already answered")`, "Already answered");
  assert.deepStrictEqual(posts.q2, [{ confirmed: true }]);
  await ev(`${ask("Sure?")}.focus()`);
  await enter();
  await sleep(200);
  assert.strictEqual(posts.q2.length, 1, "a taken question posts nothing more");
  await ev(`[...${ask("Pick one")}.querySelectorAll(".pi-opt")].find((o) => o.innerText.includes("y")).click()`);
  await answered("Pick one", "y");
  assert.deepStrictEqual(posts.q6, [{ value: "y" }]);
  // A text question takes a typed answer.
  await ev(`${ask("Your name?")}.querySelector("input").focus()`);
  for (const c of "Ada") await key(c, { text: c });
  await enter();
  await answered("Your name?", "Ada");
  assert.deepStrictEqual(posts.q3, [{ value: "Ada" }]);
  // Esc leaves it unanswered and open, and the focus goes to the composer; nothing is posted. Cancelling is its own choice, the last option, which tells the Agent so.
  await ev(`${ask("Skip this?")}.focus()`);
  await key("Escape", { code: "Escape", windowsVirtualKeyCode: 27 });
  await until(`document.activeElement === document.querySelector(".pi textarea")`, "back to the composer");
  await sleep(200);
  assert.strictEqual(await ev(`!!${ask("Skip this?")}`), true, "the question is still open");
  assert.strictEqual(posts.q5, undefined, "Esc posts nothing");
  await ev(`${ask("Skip this?")}.focus()`);
  await arrow("ArrowDown", 40);
  assert.strictEqual(await chosen("Skip this?"), "→ Cancel");
  await enter();
  await answered("Skip this?", "cancelled");
  assert.deepStrictEqual(posts.q5, [{ cancelled: true }]);
  assert(!posts.q4, "an answered question posts nothing");
  assert.strictEqual(await ev(`document.activeElement === document.querySelector(".pi textarea")`), true, "back to the composer");

  // The composer. It is focused on open (a question waiting for its answer has the focus instead, as above). Shift+Enter is a new line and `/` is text; Esc moves focus to
  // the line and keeps the draft; Enter sends the message, which the Run's stream then shows, and clears it.
  await submit("chat 2");
  await until(`location.pathname === "/chat/2" && document.activeElement === document.querySelector(".pi textarea")`, "the composer focused on open");
  assert.deepStrictEqual(await footer(), ["dev is away · your next message brings it back", "acme/mk1"]);
  const composer = () => ev(`document.querySelector(".pi textarea").value`);
  await key("/", { code: "Slash", text: "/" });
  assert.deepStrictEqual([await composer(), await ev(`document.activeElement === document.querySelector(".pi textarea")`)], ["/", true], "/ is text");
  await key("Enter", { code: "Enter", windowsVirtualKeyCode: 13, text: "\r", modifiers: 8 });
  await key("b", { text: "b" });
  assert.strictEqual(await composer(), "/\nb");
  assert.deepStrictEqual(messages, [], "Shift+Enter sends nothing");
  await key("Escape", { code: "Escape", windowsVirtualKeyCode: 27 });
  assert.strictEqual(await ev(`document.activeElement === document.querySelector(${JSON.stringify(LINE)})`), true, "Esc moves focus to the line");
  assert.strictEqual(await composer(), "/\nb", "the draft stays");
  await ev(`document.querySelector(".pi textarea").focus()`);
  await enter();
  await until(`[...document.querySelectorAll(".pi-user")].some((e) => e.innerText === "/\\nb")`, "the message in the pane");
  assert.deepStrictEqual(messages, [{ conv: 2, text: "/\nb" }]);
  assert.strictEqual(await composer(), "", "sent: the composer is clear");
  await paneIn("Hello back.");
  assert.strictEqual(await ev(`document.querySelector(".pi-working")`), null, "nothing is working after the reply");
  // A blank message is not sent. "Working…" shows while the Agent is in a tool call, until its result arrives.
  await enter();
  assert.strictEqual(messages.length, 1);
  await ev(`document.querySelector(".pi textarea").focus()`);
  for (const c of "slow one") await key(c, { text: c });
  await enter();
  await until(`!!document.querySelector(".pi-working")`, "Working…");
  assert.strictEqual(await ev(`document.querySelector(".pi-working").innerText`), "⠋ Working…");
  const run51 = chatRuns[convs[2].run];
  assert.strictEqual(messages.length, 2);
  run51.items[run51.items.length - 1] = tool("s1", "sleep 9", "slept");
  chatEmit(convs[2].run, run51.items.length - 1, run51.items.at(-1));
  await until(`!document.querySelector(".pi-working") && document.querySelector(".pi-tool.ok .pi-out")?.innerText === "slept"`, "the tool call done");
  // A live Chat Run has a cancel control, which asks on the line as the Task Run pane's does: declining posts nothing, `y` stops the Run, and the Conversation
  // stays open, its Agent away until the next message.
  const chatQuestion = `cancel Chat Run ${convs[2].run}? Its processes stop mid-turn; your next message starts a new one. [y/N]`, run51Id = convs[2].run;
  await until(`!!document.querySelector(".pi-start .pi-cancel")`, "the Chat Run's cancel control");
  await ev(`document.querySelector(".pi-start .pi-cancel").click()`);
  await outputHas(chatQuestion);
  await enter();
  await outputHas("declined");
  assert.deepStrictEqual(cancels, [], "declined: nothing posted");
  await ev(`document.querySelector(".pi-start .pi-cancel").click()`);
  await submit("y");
  await outputHas(`cancelled Chat Run ${run51Id}`);
  assert.deepStrictEqual(cancels, [`/api/runs/${run51Id}/cancel`]);
  await until(`!document.querySelector(".pi-cancel") && document.querySelector(".pi-footer").innerText.includes("dev is away")`, "the Agent away, and no cancel control");
  assert.strictEqual(await pathname(), "/chat/2", "the Conversation stays open");
  cancels.length = 0;

  // `chat <name>` starts a Conversation with a chatable Agent and opens it; `chat <name> <message>` sends the message too, the rest of the line as typed (a word that looks like a flag
  // is part of it); `chat <id>` reopens one. The Agent being chatable is the API's to say, on the line.
  await submit("chat dev");
  await until(`location.pathname === "/chat/41" && !!document.querySelector(".pi-start")`, "chat dev to the new Conversation");
  assert.deepStrictEqual([created, messages.length], [["dev"], 2], "a Conversation, and no message");
  assert((await ev(`document.querySelector(".pi-start span").innerText`)).startsWith("dev, implementer · Conversation 41 · started "));
  assert.strictEqual(await ev(`document.querySelectorAll(".pi-user").length`), 0);
  await until(`document.activeElement === document.querySelector(".pi textarea")`, "the composer focused");
  await submit("chat boss what broke last night?");
  await until(`location.pathname === "/chat/42" && [...document.querySelectorAll(".pi-user")].some((e) => e.innerText === "what broke last night?")`, "chat boss <message>");
  assert.deepStrictEqual([created, messages.at(-1)], [["dev", "boss"], { conv: 42, text: "what broke last night?" }]);
  await paneIn("Hello back.");
  await submit("chat dev --help   me");
  await until(`location.pathname === "/chat/43" && [...document.querySelectorAll(".pi-user")].some((e) => e.innerText === "--help   me")`, "a message that looks like a flag");
  assert.strictEqual(await output(), "");
  for (const [command, error] of [["chat pa", "chat: pa is not chatable"], ["chat nobody", "chat: no Agent named nobody"], ["chat 99", "chat: no Conversation 99"], ["chat 1 hello", "chat: an id takes no message"], ["chat", "chat: usage: chat <name|id> [message…]"]]) {
    await submit(command);
    await outputHas(error);
    assert.strictEqual(await pathname(), "/chat/43", `${command} goes nowhere`);
  }
  assert.deepStrictEqual([created, messages.length], [["dev", "boss", "dev", "pa", "nobody"], 4], "no message to a Conversation that was not started");
  await submit("chat 1");
  await until(`location.pathname === "/chat/1"`, "chat 1");
  await paneIn("earlier reply");

  // Agent output cannot inject markup or script: HTML in it is text, a link to javascript: is no link, and GFM (a table, bold) is rendered.
  await submit("chat dev markdown please");
  await until(`location.pathname === "/chat/44" && !!document.querySelector(".pi-asst table")`, "the Markdown reply");
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".pi-asst table tr")].map((r) => [...r.children].map((c) => c.tagName + c.innerText).join(" "))`), ["THa THb", "TD1 TD2"]);
  assert.strictEqual(await ev(`document.querySelector(".pi-asst strong").innerText`), "bold");
  // The Agent's lists keep their bullets and numbers (the app's own lists have none), and a rule is drawn (ticket 11a).
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".pi-asst li")].map((li) => getComputedStyle(li).listStyleType)`), ["disc", "decimal"]);
  assert.strictEqual(await ev(`getComputedStyle(document.querySelector(".pi-asst hr")).borderTopWidth`), "1px");
  assert.deepStrictEqual(await ev(`["img", "script", 'a[href^="javascript"]', "[onerror]"].map((s) => document.querySelectorAll(".pi " + s).length)`), [0, 0, 0, 0]);
  // Markdown cannot make the browser fetch a URL: an image is its alt text as a link the Operator may open, and nothing asks the host unprompted.
  assert.strictEqual(await ev(`[...document.querySelectorAll(".pi-asst a")].find((a) => a.innerText === "the pic")?.getAttribute("href")`), `http://127.0.0.1:${server.address().port}/evil?q=SECRET`);
  assert((await ev(`document.querySelector(".pi-asst").textContent`)).includes('<img src=x onerror="window.pwned=1">'), "the HTML is shown as text");
  await sleep(300);
  assert.strictEqual(await ev("typeof window.pwned"), "undefined", "nothing ran");
  assert.deepStrictEqual(evil, [], "the image was never requested");
  // A double Enter on `chat <name> <message>` starts one Conversation and sends one message, while the first start is still on its way.
  slowStart = 800;
  const [made, sentBefore, convsBefore] = [created.length, messages.length, Object.keys(convs).length];
  await typed("chat dev twice");
  await enter(); await enter();
  await until(`location.pathname === "/chat/45" && [...document.querySelectorAll(".pi-user")].some((e) => e.innerText === "twice")`, "chat dev twice");
  await sleep(1200);
  assert.deepStrictEqual([created.length - made, messages.length - sentBefore, Object.keys(convs).length - convsBefore], [1, 1, 1], "one Conversation, one message");
  slowStart = 0;
  // The Agent note (ticket command-line-ui/07): the Agent's own facts, its Task Runs (each a link, no Chat Run) and, when chatable, its Conversations; an unpaused
  // Agent has no unpause control.
  const never = "last unpause: never", by = "last unpause: op,";
  const note = () => ev(`document.querySelector(".note")?.innerText ?? ""`);
  const noteIn = (t) => until(`document.querySelector(".note")?.innerText.includes(${JSON.stringify(t)})`, `${t} in the note`);
  const control = `[...document.querySelectorAll(".note button")].find((b) => b.textContent === "unpause")`;
  await open("/agents/ok");
  await noteIn(never);
  assert.strictEqual(await ev(`!!(${control})`), false, "no unpause control for an Agent that is not paused");
  for (const t of ["ok", "d", "implementer · m · reports to you · $2.00 of $1.00 today · timeout 60 s · Runs at once up to the Ferro's cap"]) assert((await note()).includes(t), `the note says ${t}: ${await note()}`);
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".note a.run")].map((a) => a.getAttribute("href"))`), ["/runs/31"], "its Task Runs, each a link, and no Chat Run");
  assert((await note()).includes("runs --agent ok"), "and where the rest are");
  assert(!(await note()).includes("Conversations") && !(await note()).includes("Chat Memory"), "no Conversations or Chat Memory for an Agent that is not chatable");
  // A Title shows with the Role, a manager is a link, and a broken Agent says why.
  await open("/agents/sick");
  await noteIn("broken: no key");
  await open("/agents/boss");
  await noteIn("Lead planner (implementer) · m · reports to you");
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".note h2")].map((h) => h.textContent)`), ["Task Runs", "Conversations", "Chat Memory"]);
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".note .convs a.run")].map((a) => a.getAttribute("href"))`), ["/chat/42", "/chat/3"], "its Conversations, newest first, each a link");
  // `new` beside Conversations starts one with the Agent and opens it, as `chat boss` does.
  const madeBefore = created.length;
  await ev(`[...document.querySelectorAll(".note button")].find((b) => b.textContent === "new").click()`);
  await until(`location.pathname.startsWith("/chat/") && location.pathname !== "/chat/42" && !!document.querySelector(".pi textarea")`, "new: the new Conversation");
  assert.deepStrictEqual(created.slice(madeBefore), ["boss"], "new: one Conversation, with boss");
  await open("/agents/nobody");
  await text("Could not load Agent: 404 no such Agent");
  // `agent unpause` on an Agent that is not paused, or not there, is an error line and asks nothing.
  await submit("agent unpause ok");
  await outputHas("agent unpause: ok is not paused");
  assert(!(await output()).includes("[y/N]"));
  await submit("y");
  await submit("agent unpause nobody");
  await outputHas("agent unpause: no Agent named nobody");
  await submit("agent unpause");
  await outputHas("agent unpause: usage: agent unpause <name>");
  assert.deepStrictEqual(unpauses, []);
  // A paused Agent says until when and has the control. `agent unpause` asks on the line and Enter on its own declines; the control asks the same question, and only `y` POSTs.
  const sure = "unpause pa? It may spend up to its daily cost cap again from now. [y/N]";
  await open("/agents/pa");
  await noteIn("paused until 2099-01-01 00:00 UTC");
  await noteIn(never);
  await submit("agent unpause pa");
  await outputHas(sure);
  assert.strictEqual(await pathname(), "/agents/pa");
  await enter();
  await outputHas("declined");
  assert.deepStrictEqual(unpauses, [], "declined: nothing posted");
  // Tab onto the control shows where the keyboard is (ticket 11a): `all: unset` took the browser's ring away.
  await ev(`document.querySelector(".note a.run").focus()`); // the first link after it: Shift+Tab
  await key("Tab", { code: "Tab", windowsVirtualKeyCode: 9, modifiers: 8 });
  assert.strictEqual(await ev(`document.activeElement === ${control}`), true, "Tab reaches the unpause control");
  assert.notStrictEqual(await ev(`getComputedStyle(${control}).outlineStyle`), "none", "the focused control has an outline");
  await ev(`${control}.click()`);
  await outputHas(sure);
  assert.strictEqual(await ev(`document.activeElement === document.querySelector(${JSON.stringify(LINE)})`), true, "the line is focused for the answer");
  await submit("n");
  await outputHas("declined");
  await ev(`${control}.click()`);
  await outputHas(sure);
  assert.deepStrictEqual(unpauses, []);
  await submit("y");
  await outputHas("unpaused pa");
  await noteIn(by);
  await until(`!(${control})`, "the control gone");
  assert.deepStrictEqual(unpauses, ["/api/agents/pa/unpause"]);
  noDialogs();
  // A question left on the line does not outlive a navigation: the next Enter does the Operator's new command.
  paused = true;
  await open("/agents/pa");
  await submit("agent unpause pa");
  await outputHas(sure);
  await ev(`document.querySelector(${JSON.stringify(light("boss"))}).click()`);
  await until(`location.pathname === "/agents/boss" && !document.querySelector("output").innerText.includes("[y/N]")`, "the question cleared by the navigation");
  await submit("home");
  await until(`location.pathname === "/"`, "home after the question");
  assert(!(await output()).includes("declined"), "the Enter answered nothing");
  assert.deepStrictEqual(unpauses, ["/api/agents/pa/unpause"]);
  // And by the line, with `y`.
  await open("/agents/pa");
  await submit("agent unpause pa");
  await outputHas(sure);
  await submit("y");
  await outputHas("unpaused pa");
  await noteIn(by);
  assert.deepStrictEqual(unpauses, ["/api/agents/pa/unpause", "/api/agents/pa/unpause"]);
  noDialogs();
  // The Chat Memory editor in the note of a chatable Agent: the file as it stands, the counter in bytes, and where and when it last changed. `memory <name>` opens the
  // note with the editor focused; a non-chatable or unknown Agent is an error line, and nothing opens.
  await submit("memory boss");
  await until(`location.pathname === "/agents/boss" && document.activeElement === document.querySelector(".note textarea")`, "memory boss: the editor focused");
  await noteIn(`${Buffer.byteLength(memContent)} / 16384 bytes`);
  await noteIn("last changed 2026-01-01 00:00 UTC in Conversation #2");
  assert.strictEqual(await ev(`document.querySelector('.note a[href="/chat/2"]')?.innerText`), "Conversation #2");
  assert.strictEqual(await ev(`document.querySelector(".note textarea").value`), memContent);
  assert(!(await note()).includes("not saved yet"));
  for (const [command, error] of [["memory pa", "memory: pa is not chatable"], ["memory nobody", "memory: no Agent named nobody"], ["memory", "memory: usage: memory <name>"]]) {
    await submit(command);
    await outputHas(error);
    assert.strictEqual(await pathname(), "/agents/boss", `${command} goes nowhere`);
  }
  await submit("agent boss");
  await until(`location.search === ""`, "the plain note");
  await ev(`document.activeElement.blur()`);
  await submit("memory boss");
  await until(`location.search === "?memory" && document.activeElement === document.querySelector(".note textarea")`, "memory boss from the plain note");
  const setMemory = (t) => ev(`(() => { const a = document.querySelector("textarea"); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(a, ${JSON.stringify(t)}); a.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  const save = `[...document.querySelectorAll(".note button")].find(b => b.textContent === "save")`;
  await until(disabled(save), "save disabled while nothing is edited");
  // Over the cap: the counter says so, "not saved yet" is shown, save is refused, and nothing reaches the API.
  await setMemory("z".repeat(16385));
  await noteIn("16385 / 16384 bytes");
  await noteIn("not saved yet");
  await noteIn("Over the cap");
  await until(disabled(save), "save disabled over the cap");
  await ev(`${save}.click()`);
  await sleep(200);
  assert.deepStrictEqual(memPuts, [], "over the cap: nothing sent");
  // Within it: save PUTs the whole memory and the note reloads the record, which now names the Operator (and no Conversation); "not saved yet" is gone.
  const edited = "# Notes\nprefers tabs";
  await setMemory(edited);
  await noteIn(`${Buffer.byteLength(edited)} / 16384 bytes`);
  assert(!(await note()).includes("Over the cap") && (await note()).includes("not saved yet"));
  await until(`!${disabled(save)}`, "save enabled under the cap");
  // The editor never goes back to the old text while the reload is on its way (ticket command-line-ui/09a).
  memDelay = 600;
  await ev(`${save}.click()`);
  const seen = new Set();
  for (let i = 0; i < 200 && !(await note()).includes("by the Operator (op)"); i++) (seen.add(await ev(`document.querySelector(".note textarea").value`)), await sleep(25));
  memDelay = 0;
  assert.deepStrictEqual([...seen], [edited], "between the PUT and the reloaded memory the textarea reads what was saved");
  await until(`!document.querySelector(".note").innerText.includes("Conversation #2")`, "the last change replaced");
  await noteIn("by the Operator (op)");
  assert(!(await note()).includes("not saved yet"));
  assert.deepStrictEqual(memPuts, [{ content: edited }]);
  assert.strictEqual(await ev(`document.querySelector(".note textarea").value`), edited);
  // A memory nobody has changed says so.
  memory = { ...memory, last_change: null };
  await open("/agents/boss");
  await noteIn("never changed");

  // The line and the tree sit in the same place and at the same size on every view, and the prompt is the URL's path.
  let first;
  for (const p of ["/", "/runs/9", "/agents/pa", "/chat/1", "/agents/ok"]) {
    await open(p);
    await until(`!!document.querySelector('[aria-label="you, the Operator"]') && !!document.querySelector(${JSON.stringify(light("boss"))})`, "the tree drawn"); // "you" renders before `/api/agents` answers
    const placed = [await ev(`(() => { const r = document.querySelector(${JSON.stringify(LINE)}).closest("label").getBoundingClientRect(); return [r.left, r.top, r.width, r.height]; })()`), await rect('[aria-label="you, the Operator"]'), await rect('[aria-label="Agents"]')];
    first ??= placed;
    assert.deepStrictEqual(placed, first, `the line and the tree on ${p}`);
  }
  assert.strictEqual(await ev(`document.querySelector("output").getAttribute("aria-live")`), "polite");
  // An empty line shows examples of what it takes, naming an Agent of this Ferro, and the row under it says how to use it (ticket command-line-ui/12).
  assert.strictEqual(await ev(`document.querySelector(${JSON.stringify(LINE)}).placeholder`), "chat boss");
  assert.strictEqual(await ev(`document.querySelector(".line .hint").innerText`), "/ to type · Tab completes · Esc then Tab leaves the line · ↑↓ history · help lists what it takes");
  // The top bar over the line: `ferro`, home; the clock in UTC; `sign out` (its click is with `logout`, below).
  assert.deepStrictEqual(await ev(`[...document.querySelector("header.top").children].map((e) => [e.tagName, e.innerText, e.getAttribute("href")])`).then((r) => r.map(([t, x, h]) => [t, /^\d\d:\d\d UTC$/.test(x) ? "HH:MM UTC" : x, h])),
    [["A", "ferro", "/"], ["SPAN", "HH:MM UTC", null], ["BUTTON", "sign out", null]]);

  // The lights: name and Title (the Role when there is none), state from the API, laid out as a tree under "you" (children by Role, a parent centred over its children).
  await open("/");
  for (const l of ["boss, Lead planner: working", "dev, implementer: idle", "pa, reviewer: idle", "nap, planner: paused", "sick, planner: broken", "ok, implementer: idle", "constructor, implementer: idle", "valueOf, implementer: idle"]) {
    await until(`!!document.querySelector('a[aria-label="${l}"]')`, `the light ${l}`);
  }
  const [name, sub] = await ev(`document.querySelector(${JSON.stringify(light("boss"))}).innerText.split("\\n")`);
  assert.deepStrictEqual([name, sub], ["boss", "Lead planner"]);
  assert.deepStrictEqual(await ev(`document.querySelector(${JSON.stringify(light("dev"))}).innerText.split("\\n")`).then((t) => t.slice(0, 2)), ["dev", "implementer"], "no Title: the Role");
  // Each state's look, not only its label: lit (glow fill and shadow), dim (the faded dot), a clay ring with no fill, a clay fill.
  const dot = (n) => ev(`(() => { const s = getComputedStyle(document.querySelector(${JSON.stringify(light(n))}).querySelector(".dot")); return { bg: s.backgroundColor, border: s.borderTopWidth === "0px" ? "none" : s.borderTopColor + " " + s.borderTopWidth, shadow: s.boxShadow !== "none", opacity: s.opacity }; })()`);
  assert.deepStrictEqual(await dot("boss"), { bg: "rgb(242, 247, 249)", border: "none", shadow: true, opacity: "1" }, "working: lit");
  assert.deepStrictEqual(await dot("dev"), { bg: "rgb(0, 147, 163)", border: "none", shadow: false, opacity: "0.7" }, "idle: dim");
  assert.deepStrictEqual(await dot("nap"), { bg: "rgba(0, 0, 0, 0)", border: "rgb(211, 70, 77) 1px", shadow: false, opacity: "1" }, "paused: a clay ring");
  assert.deepStrictEqual(await dot("sick"), { bg: "rgb(211, 70, 77)", border: "none", shadow: false, opacity: "1" }, "broken: clay");
  const at = async (sel) => (([x, y]) => ({ x, y }))(await rect(sel));
  const [you, boss, ok, nap, sick, dev, pa] = await Promise.all(['[aria-label="you, the Operator"]', ...["boss", "ok", "nap", "sick", "dev", "pa"].map(light)].map(at));
  assert(you.y < boss.y && boss.y === ok.y && boss.y < nap.y && nap.y === pa.y, "depth follows reportsTo");
  assert(nap.x < sick.x && sick.x < dev.x && dev.x < pa.x && boss.x < ok.x, "children are ordered by Role");
  assert(Math.abs(boss.x - (nap.x + pa.x) / 2) < 1, "a parent is centred over its children");
  assert(Math.abs(you.x - (boss.x + ok.x) / 2) < 1);
  assert.strictEqual(await ev(`getComputedStyle(document.querySelector('[aria-label="Agents"]')).overflowX`), "auto");
  // The ticker: the finished Task Runs, each a link.
  assert.strictEqual(await ev(`document.querySelector('footer a[href="/runs/12"]')?.textContent ?? null`).then((t) => t?.includes("dev")), true);
  // The state comes from polling: when boss's Run ends its light dims, with nobody reloading.
  liveBoss = false;
  await until(`!!document.querySelector('a[aria-label="boss, Lead planner: idle"]')`, "boss idle after the next poll");

  // The `agents` list shows the Title too, or the Role when there is none.
  await open("/agents");
  await until(`document.querySelectorAll(".agents a.run").length === 8`, "the agents list");
  const cells = (n) => ev(`(a => [a.getAttribute("href"), ...[...a.children].map((c) => c.innerText)])([...document.querySelectorAll(".agents a.run")].find((a) => a.firstChild.innerText === ${JSON.stringify(n)}))`);
  assert.deepStrictEqual(await cells("boss"), ["/agents/boss", "boss", "Lead planner", "owner", "idle"]);
  assert.deepStrictEqual(await cells("dev"), ["/agents/dev", "dev", "implementer", "implementer", "idle"]);
  assert.deepStrictEqual(await cells("nap"), ["/agents/nap", "nap", "planner", "planner", "paused"]);
  assert.deepStrictEqual(await cells("sick"), ["/agents/sick", "sick", "planner", "planner", "broken"]);

  // The viewed Agent's light is marked, and a click on a light opens its Agent. The old view stays until the new one's data is in (here 400 ms
  // late): no frame of the page without one of the two Agent pages, and the prompt already names the new path.
  await open("/agents/pa");
  await noteIn(by);
  assert.strictEqual(await ev(`document.querySelector(${JSON.stringify(light("pa"))}).getAttribute("aria-current")`), "page");
  assert.strictEqual(await ev(`document.querySelector(${JSON.stringify(light("ok"))}).getAttribute("aria-current")`), null);
  slowOk = 400;
  await ev(`document.querySelector(${JSON.stringify(light("ok"))}).click()`);
  let held = null, last = "";
  for (let i = 0; i < 80 && !last.includes(never); i++) {
    last = await ev("document.body.innerText");
    assert(last.includes(by) || last.includes(never), `a blank frame: ${last}`);
    held ??= last.includes(by) && last.includes("ferro:/agents/ok$");
    await sleep(25);
  }
  slowOk = 0;
  assert(held, "the old view stayed up while the new one loaded");
  assert.strictEqual(await pathname(), "/agents/ok");
  // A page that is later than 600 ms does not hold the old one longer: by about a second the new view is up (and its own data, 2 s late, is not).
  await open("/agents/pa");
  await noteIn(by);
  slowOk = 2000;
  await ev(`document.querySelector(${JSON.stringify(light("ok"))}).click()`);
  await sleep(300);
  assert((await ev("document.body.innerText")).includes(by), "still the old view at 300 ms");
  await sleep(700);
  const late = await ev("document.body.innerText");
  assert(!late.includes(by) && late.includes("ferro:/agents/ok$"), `the new view by about 1 s: ${late}`);
  slowOk = 0;
  await noteIn(never);

  // `/` outside a text box focuses the line; inside one it is just a character.
  await ev("document.activeElement.blur()");
  await key("/", { code: "Slash", text: "/" });
  assert.strictEqual(await ev(`document.activeElement === document.querySelector(${JSON.stringify(LINE)})`), true);
  assert.strictEqual(await lineValue(), "");
  await submit("agent boss");
  await until(`!!document.querySelector("textarea")`, "the Chat Memory editor");
  await ev(`document.querySelector("textarea").focus()`);
  await key("/", { code: "Slash", text: "/" });
  assert.strictEqual(await ev("document.activeElement.tagName"), "TEXTAREA");

  // Each navigation command lands on today's URL for its view, and the line clears.
  for (const [command, to] of [["home", "/"], ["agents", "/agents"], ["runs", "/runs"], ["run 9", "/runs/9"], ["agent pa", "/agents/pa"], ["chats", "/chat"], ["chat 1", "/chat/1"]]) {
    await submit(command);
    await until(`location.pathname === ${JSON.stringify(to)}`, `${command} to ${to}`);
    await until(`document.querySelector(${JSON.stringify(LINE)}).value === ""`, `the line cleared after ${command}`);
    await text(`ferro:${to}$`);
  }
  // Enter on an empty (or blank) line does nothing.
  const steps = await ev("history.length");
  await ev(`document.querySelector(${JSON.stringify(LINE)}).focus()`);
  await enter();
  await typed("  "); await enter();
  await sleep(200);
  assert.deepStrictEqual([await pathname(), await ev("history.length"), await output()], ["/chat/1", steps, ""]);
  // Going where the Operator already is adds no history entry (Back would need another press).
  await open("/");
  const here = await ev("history.length");
  await submit("home");
  await sleep(300);
  assert.deepStrictEqual([await pathname(), await ev("history.length")], ["/", here], "home on /");
  await ev(`document.querySelector(${JSON.stringify(light("boss"))}).click()`);
  await until(`location.pathname === "/agents/boss"`, "a click on a light");
  const there = await ev("history.length");
  await ev(`document.querySelector(${JSON.stringify(light("boss"))}).click()`);
  await sleep(300);
  assert.strictEqual(await ev("history.length"), there, "a click on the Agent being viewed");
  await submit("chat 1"); // back to where the next checks expect to be
  await until(`location.pathname === "/chat/1"`, "chat 1");

  // An unknown first word says so, and offers the command, Agent or Run it is close to or is the name of; it clears on the next keystroke.
  await submit("zzz");
  await outputHas("ferro: no such command: zzz");
  assert(!(await output()).includes("did you mean"));
  await submit("pa");
  await outputHas('ferro: no such command: pa');
  await outputHas('did you mean "agent pa"?');
  await submit("11");
  await outputHas('did you mean "run 11"?');
  await submit("agnts");
  await outputHas('did you mean "agents"?');
  // The closest command, not the first within reach: `agnt` is one edit from `agent` and two from `agents`; `cha` likewise `chat` and `chats`.
  await submit("agnt");
  await outputHas('did you mean "agent"?');
  await submit("cha");
  await outputHas('did you mean "chat"?');
  await key("x", { text: "x" });
  assert.strictEqual(await output(), "");
  assert.strictEqual(await pathname(), "/chat/1", "an unknown command goes nowhere");
  // `agent <name>` typed before the first poll of the Agents has answered is not "no Agent": the API is asked.
  slowList = true;
  await open("/");
  await submit("agent pa");
  await until(`location.pathname === "/agents/pa"`, "agent pa before the list is in");
  assert(!(await output()).includes("no Agent"), "no verdict from an empty list");
  slowList = false;
  await open("/chat/1");
  // A command's own failure is one line.
  await submit("run 9999");
  await outputHas("run: no Task Run 9999");
  // A check that fails otherwise (here the API rejecting the id) is told on the line, and the view does not open.
  await submit("run 99999999999999999999999");
  await outputHas("run: 400 invalid id");
  assert.strictEqual(await pathname(), "/chat/1");
  await submit("agent nobody");
  await outputHas("agent: no Agent named nobody");
  await submit("run abc");
  await outputHas("run: usage: run <id>");
  assert.strictEqual(await pathname(), "/chat/1");
  // help lists every command; help <command> shows its flags and an example.
  await submit("help");
  await until(`document.querySelector("output").innerText.includes("help [command]")`, "the help block");
  for (const c of ["home", "runs", "run <id>", "agents", "agent <name>", "chats [--agent A]", "chat <name|id> [message…]", "help"]) assert((await output()).includes(c), `help lists ${c}`);
  assert.strictEqual(await lineValue(), "");
  await submit("help agent");
  await outputHas("agent <name>");
  await outputHas("example: agent tomas");
  await submit("help nope");
  await outputHas("help: no such command: nope");

  // The Task Run lists (ticket command-line-ui/04). A list's rows, its heading and its older line, read from the tr.
  const rows = () => ev(`[...document.querySelectorAll(".runs a.run")].map((a) => { const c = (k) => a.querySelector("." + k).innerText; return { href: a.getAttribute("href"), id: +c("id").replace("#", ""), agent: c("agent"), item: c("item"), state: c("state"), duration: c("duration") }; })`);
  const heading = () => ev(`document.querySelector(".runs h1")?.innerText`);
  const older = () => ev(`(a => a && [a.innerText, a.getAttribute("href")])(document.querySelector(".runs a.older"))`);
  const search = () => ev("location.search");
  // Types `command`, waits for the list it should open (its URL's query and its heading) and its rows.
  const list = async (command, query, title) => {
    await submit(command);
    await until(`location.pathname === "/runs" && location.search === ${JSON.stringify(query)} && document.querySelector(".runs h1")?.innerText === ${JSON.stringify(title)} && !!document.querySelector(".runs a.run, .runs p")`, `${command} to ${query} titled ${title}`);
    return rows();
  };
  const ids = (rs) => rs.map((r) => r.id);
  await open("/chat/1");
  let tr = await list("runs", "", "Task Runs");
  // 60 a tr, newest first, no Chat Run; each row has its id, Agent, item, state and duration, and links to the Run.
  assert.strictEqual(tr.length, 60);
  assert.deepStrictEqual([tr[0].id, tr[59].id], [130, 71]);
  assert(!ids(tr).includes(200), "a Chat Run is not a Task Run");
  assert.deepStrictEqual(tr[0], { href: "/runs/130", id: 130, agent: "dev", item: "ferro/s#5", state: "succeeded", duration: "1m 0s" });
  assert(listRequests.every((u) => !u.includes("task=true") || u.includes("limit=60")), `60 a tr: ${listRequests}`);
  // The older line names the same command with the cursor, and clicking it shows the next tr, then the last, which has no older line.
  assert.deepStrictEqual(await older(), ["… older: runs --before 71", "/runs?before=71"]);
  await ev(`document.querySelector(".runs a.older").click()`);
  await until(`location.search === "?before=71" && document.querySelector(".runs h1")?.innerText === "Task Runs older than #71" && document.querySelector(".runs a.run .id")?.innerText === "70"`, "the next tr");
  tr = await rows();
  assert.deepStrictEqual([tr.length, tr[0].id, tr[59].id], [60, 70, 11]);
  assert.deepStrictEqual(await older(), ["… older: runs --before 11", "/runs?before=11"]);
  tr = await list("runs --before 11", "?before=11", "Task Runs older than #11");
  assert.deepStrictEqual(ids(tr), [10, 9, 8, 7, 6, 5, 4, 3, 2, 1]);
  assert.strictEqual(await older(), null, "no older line on the last tr");
  // Each flag, and its words in the heading.
  tr = await list("runs --agent dev", "?agent=dev", "Task Runs by dev");
  assert(tr.every((r) => r.agent === "dev") && tr.length === 60 && tr[0].id === 130);
  tr = await list("runs --state failed", "?state=failed", "Task Runs in state failed");
  assert(tr.every((r) => r.state === "failed") && tr.length === 43);
  tr = await list("runs --trigger review", "?trigger=review", "Task Runs triggered by review");
  assert(tr.length === 33 && ids(tr).every((i) => i % 4 === 1));
  tr = await list("runs --repo ferro/s", "?repo=ferro%2Fs", "Task Runs in ferro/s");
  assert(tr.length === 24 && tr.every((r) => r.item.startsWith("ferro/s#")));
  // An item reaches back beyond the latest 60: Run 3 is on the last tr.
  tr = await list("runs --item ferro/r#14", "?item=ferro%2Fr%2314", "Task Runs on ferro/r#14");
  assert.deepStrictEqual(ids(tr), [125, 70, 3]);
  assert.strictEqual(await older(), null);
  // Any combination, in any order, is one list at one URL; `--item` pages with the cursor too.
  const wanted = [126, 120, 114, 108, 102, 96, 90, 84, 78, 72, 66, 60, 54, 48, 42, 36, 30, 24, 18, 12, 6];
  assert.deepStrictEqual(ids(await list("runs --agent dev --state failed", "?agent=dev&state=failed", "Task Runs by dev, in state failed")), wanted);
  tr = await list("runs --state failed --agent dev", "?agent=dev&state=failed", "Task Runs by dev, in state failed");
  assert.deepStrictEqual(ids(tr), wanted);
  tr = await list("runs --before 100 --trigger issue --repo ferro/r --state succeeded --agent dev", "?agent=dev&state=succeeded&repo=ferro%2Fr&trigger=issue&before=100", "Task Runs by dev, in state succeeded, in ferro/r, triggered by issue, older than #100");
  assert(tr.length > 0 && tr.every((r) => r.id < 100 && r.agent === "dev" && r.state === "succeeded" && r.item.startsWith("ferro/r#")));
  // Paging keeps the filters: the older line is the same command with the cursor, and its tr has the same filters.
  tr = await list("runs --repo ferro/r", "?repo=ferro%2Fr", "Task Runs in ferro/r");
  assert.strictEqual(tr.length, 60);
  const cursor = tr[59].id;
  assert.deepStrictEqual(await older(), [`… older: runs --repo ferro/r --before ${cursor}`, `/runs?repo=ferro%2Fr&before=${cursor}`]);
  await ev(`document.querySelector(".runs a.older").click()`);
  await until(`location.search === "?repo=ferro%2Fr&before=${cursor}" && document.querySelector(".runs h1")?.innerText === "Task Runs in ferro/r, older than #${cursor}" && !!document.querySelector(".runs a.run")`, "the next tr of the repo");
  tr = await rows();
  assert(tr.length > 0 && tr.every((r) => r.item.startsWith("ferro/r#") && r.id < cursor), "the same filters");
  // A reload reopens the same list from the URL alone, and a command from a filtered list unfilters it.
  await cdp("Page.navigate", { url: `${base}/runs?agent=dev&state=failed` });
  await until(`document.querySelector(".runs h1")?.innerText === "Task Runs by dev, in state failed" && !!document.querySelector(".runs a.run")`, "the reloaded list");
  assert.deepStrictEqual(ids(await rows()), wanted);
  assert.strictEqual(await ev(`document.querySelector(".prompt").innerText`), "ferro:/runs$");
  await submit("home");
  await until(`location.pathname === "/" && location.search === "" && !!document.querySelector(".home") && !document.querySelector(".runs h1")`, "home from a filtered list is the home note, not the Task Runs");
  await submit("runs --agent dev");
  await until(`location.search === "?agent=dev" && document.querySelector(".runs h1")?.innerText === "Task Runs by dev"`, "a filter again");
  await submit("runs");
  await until(`location.pathname === "/runs" && location.search === "" && document.querySelector(".runs h1")?.innerText === "Task Runs" && document.querySelector(".runs a.run .id")?.innerText === "130"`, "runs from a filtered list");
  assert.strictEqual(await ev("document.querySelectorAll('.runs a.run').length"), 60);
  // A list that is empty says so.
  tr = await list("runs --agent nobody", "?agent=nobody", "Task Runs by nobody");
  assert.deepStrictEqual(tr, []);
  await until(`document.querySelector(".runs p")?.innerText === "No Task Runs."`, "the empty list's note");
  // Wrong flags and values are one line each, and nothing opens.
  await open("/chat/1");
  for (const [command, error] of [
    ["runs --bogus 1", "runs: unknown flag --bogus"], ["runs --state", "runs: --state needs a value"], ["runs --state --agent dev", "runs: --state needs a value"],
    ["runs --state nope", "runs: no such state: nope"], ["runs --trigger chat", "runs: no such trigger: chat"], ["runs --item hyttebok", "runs: --item must be repo#N"],
    ["runs --item #14", "runs: --item must be repo#N"], ["runs --before x", "runs: --before must be ID"], ["runs --repo a/b --item c/d#1", "runs: --repo and --item name different repositories"],
    ["runs now", "runs: usage: runs [--agent A]"],
  ]) {
    await submit(command);
    await outputHas(error);
    assert.strictEqual(await pathname(), "/chat/1", `${command} goes nowhere`);
  }
  await submit("help runs");
  for (const f of ["--agent A", "--state S", "--repo R", "--trigger T", "--item repo#N", "--before ID", "example: runs --agent tomas --state failed"]) await outputHas(f);

  // The home note (ticket command-line-ui/08): who is working on what and for how long, then what needs the Operator. A page opened with nothing asked yet learns of the
  // questions by polling. Each sentence links where it says; a Chat Run "has a Conversation open with you" and links to its Conversation.
  const homeLines = () => ev(`[...document.querySelectorAll(".home p")].map((p) => p.innerText.replace(/, \\d\\S*( \\d\\S*)? in\\./, ", D in."))`);
  const homeIs = (lines) => until(`JSON.stringify([...document.querySelectorAll(".home p")].map((p) => p.innerText.replace(/, \\d\\S*( \\d\\S*)? in\\./, ", D in."))) === ${JSON.stringify(JSON.stringify(lines))}`, `the home note ${lines.join(" | ")}`);
  const homeLinks = () => ev(`[...document.querySelectorAll(".home a")].map((a) => a.getAttribute("href"))`);
  const names = () => ev(`[...document.querySelectorAll("a.node")].map((a) => a.getAttribute("aria-label"))`);
  const needs = () => ev(`Object.fromEntries([...document.querySelectorAll("a.node")].map((a) => [a.getAttribute("aria-label").split(",")[0], a.querySelector(".need")?.innerText ?? null]))`);
  const escLinks = () => ev(`[...document.querySelectorAll('[aria-label="Agents"] .need a')].map((a) => [a.innerText, a.getAttribute("href")])`);
  const [issues, pulls] = ["/gitea/issues?type=assigned&state=open", "/gitea/pulls?type=assigned&state=open"];
  liveBoss = true; paused = true; calm = false; asks = []; esc = { issues: 2, pulls: 1 };
  extraRuns = [{ ...row(21, "dev", "running", "chat"), conversation: 1 }];
  await open("/");
  await until(`!!document.querySelector(".home p")`, "the home note");
  assert(!(await homeLines()).includes("dev asks you: Deploy now?"));
  asks = [asked("q9", 1, "dev", "Deploy now?"), asked("q8", 2, "nap", "Which colour?"), asked("q7", 3, "sick", "Why?"), asked("q6", 3, "boss", "Wait?")];
  await homeIs([
    "boss is on ferro/r#11, D in.", "dev has a Conversation open with you, D in.",
    "dev asks you: Deploy now?", "nap asks you: Which colour?", "sick asks you: Why?", "boss asks you: Wait?",
    "pa is paused until 2099-01-01 00:00 UTC. Type agent unpause pa.", "nap is paused until 2099-01-01 00:00 UTC. Type agent unpause nap.",
    "sick is broken: no key.", "2 issues and 1 pull request are assigned to you in Gitea.",
  ]);
  assert.deepStrictEqual(await homeLinks(), [
    "/agents/boss", "/runs/11", "/agents/dev", "/chat/1", "/agents/dev", "/chat/1", "/agents/nap", "/chat/2", "/agents/sick", "/chat/3", "/agents/boss", "/chat/3",
    "/agents/pa", "/agents/nap", "/agents/sick", issues, pulls,
  ]);
  // The lights: the need label under each, "broken", then "paused", then "asks you", and part of the accessible name (a paused or broken light's state is its label already).
  assert.deepStrictEqual(await names(), ["boss, Lead planner: working, asks you", "dev, implementer: working, asks you", "pa, reviewer: paused", "nap, planner: paused", "sick, planner: broken", "ok, implementer: idle", "constructor, implementer: idle", "valueOf, implementer: idle"]);
  assert.deepStrictEqual(await needs(), { boss: "asks you", dev: "asks you", pa: "paused", nap: "paused", sick: "broken", ok: null, constructor: null, valueOf: null });
  assert.strictEqual(await ev(`getComputedStyle(document.querySelector(${JSON.stringify(light("nap"))}).querySelector(".need")).color`), "rgb(211, 70, 77)");
  // "you" shows the Escalation counts, each a link to the Operator's assigned view in Gitea.
  assert.deepStrictEqual(await escLinks(), [["2 issues", issues], ["1 pull request", pulls]]);
  // The unpause command in the note asks on the line, like the note's own control; declined, nothing is posted.
  const unpaused = unpauses.length;
  await ev(`[...document.querySelectorAll(".home button")].find((b) => b.textContent === "agent unpause pa").click()`);
  await outputHas(sure);
  await submit("n");
  await outputHas("declined");
  assert.strictEqual(unpauses.length, unpaused);
  // `agents` says working, idle or what it needs, by the same precedence.
  await submit("agents");
  await until(`document.querySelectorAll(".agents a.run").length === 8`, "the agents list");
  assert.deepStrictEqual(Object.fromEntries(await Promise.all(["boss", "dev", "pa", "nap", "sick", "ok"].map(async (n) => [n, (await cells(n)).at(-1)]))), { boss: "asks you", dev: "asks you", pa: "paused", nap: "paused", sick: "broken", ok: "idle" });
  // Nothing needs the Operator: the note says so, and the field has no label and no count.
  calm = true; liveBoss = false; asks = []; esc = { issues: 0, pulls: 0 };
  extraRuns = [row(61, "dev", "succeeded", "issue"), row(62, "boss", "timed_out", "review"), { ...row(63, "dev", "succeeded", "chat"), conversation: 1 }, row(64, "boss", "cancelled", "issue"),
    row(65, "dev", "interrupted", "rework"), row(66, "boss", "failed", "issue"), row(67, "dev", "succeeded", "issue")];
  await submit("home");
  await homeIs(["No Task Run is going, and nobody is talking with you.", "Nothing needs you."]);
  assert.deepStrictEqual(await homeLinks(), []);
  assert.deepStrictEqual(Object.values(await needs()).filter(Boolean), []);
  assert.deepStrictEqual(await escLinks(), []);
  assert((await names()).every((n) => /: (idle|working)$/.test(n)), `no state beyond idle: ${await names()}`);
  // An Escalation alone is not "nothing": the note says so, with the links.
  esc = { issues: 1, pulls: 0 };
  await homeIs(["No Task Run is going, and nobody is talking with you.", "1 issue and 0 pull requests are assigned to you in Gitea."]);
  assert.deepStrictEqual(await escLinks(), [["1 issue", issues], ["0 pull requests", pulls]]);
  // Until /api/escalations has answered once, the note does not say "Nothing needs you." (it does not know), and the poll never has a second request out while the first is:
  // a Gitea that hangs would otherwise use up the page's connections, one more every 5 s (ticket command-line-ui/09a).
  // (The browser's cache is off for it: with it on, Chromium queues a second request for a URL whose first is still out, and the server would never see it.)
  esc = { issues: 0, pulls: 0 }; holdEsc = true; escRequests = 0;
  await cdp("Network.enable", {});
  await cdp("Network.setCacheDisabled", { cacheDisabled: true });
  await open("/");
  await until(`document.querySelector(".home p")?.innerText.startsWith("No Task Run is going")`, "the home note while Gitea has not answered");
  await sleep(5600); // past the 5 s poll
  assert(!(await ev("document.body.innerText")).includes("Nothing needs you."), "no claim that nothing needs the Operator before the Escalations are known");
  assert.strictEqual(escRequests, 1, "no second request to /api/escalations while the first is out");
  holdEsc = false;
  await cdp("Network.setCacheDisabled", { cacheDisabled: false });
  heldEsc.splice(0).forEach((r) => r.end(JSON.stringify(esc)));
  await homeIs(["No Task Run is going, and nobody is talking with you.", "Nothing needs you."]);
  // The ticker: the last 6 finished Task Runs, never a Chat Run (63) nor a seventh (66, 67), each a link coloured by state: clay for a Run that failed, timed out or was interrupted.
  const ticker = () => ev(`[...document.querySelectorAll("footer a")].map((a) => [a.getAttribute("href"), a.innerText, getComputedStyle(a).color])`);
  const [clay, dimmed] = ["rgb(211, 70, 77)", "rgb(0, 147, 163)"];
  await until(`document.querySelectorAll("footer a").length === 6 && document.querySelector("footer a:nth-child(3)").getAttribute("href") === "/runs/61"`, "the ticker");
  assert.deepStrictEqual(await ticker(), [["/runs/11", "11 boss succeeded", dimmed], ["/runs/12", "12 dev failed", clay], ["/runs/61", "61 dev succeeded", dimmed], ["/runs/62", "62 boss timed out", clay], ["/runs/64", "64 boss cancelled", dimmed], ["/runs/65", "65 dev interrupted", clay]]);
  await ev(`document.querySelector('footer a[href="/runs/61"]').click()`);
  await until(`location.pathname === "/runs/61"`, "a click on the ticker");
  calm = false; extraRuns = []; esc = { issues: 2, pulls: 1 }; paused = false;

  // The Task Run pane (ticket command-line-ui/05). Every Run in the lights is live or not by the latest Runs; only the open one has a stream.
  paneRuns = true;
  eventRequests.length = 0;
  await open("/runs/8");
  await paneIn("Reading the code.");
  // The header: the Agent with its Role, the Run, the item in Gitea, the trigger; and `close`.
  assert.strictEqual(await ev(`document.querySelector(".pi-start span").innerText`), "dev, implementer · Task Run 8 · ferro/r#1 · issue");
  assert.strictEqual(await ev(`document.querySelector(".pi-start span a").getAttribute("href")`), "http://x/i");
  assert.strictEqual(await ev(`document.querySelector(".pi-start a.pi-close").innerText`), "close");
  // The first prompt is the task; the Agent's text is Markdown; a tool call is a box, pending while it has no result.
  assert.strictEqual(await ev(`document.querySelector(".pi-custom").innerText`), "the task fix the bug in x");
  assert.strictEqual(await ev(`document.querySelector(".pi-asst").textContent`), "Reading the code.");
  assert.strictEqual(await ev(`document.querySelector(".pi-tool.pending .pi-tool-title").innerText`), "$ ls");
  // Read only: where a Conversation has its composer, it says so, and offers cancel while live. The footer: state, duration, cost, model.
  assert.strictEqual(await ev(`document.querySelector(".pi textarea")`), null);
  assert.strictEqual(await ev(`document.querySelector(".pi-readonly").innerText.includes("A Task Run takes no messages")`), true);
  assert.strictEqual(await ev(`document.querySelector(".pi-readonly button.pi-cancel")?.innerText`), "cancel");
  const [state, model] = await footer();
  assert(/^running · \S+( \S+)? · -$/.test(state) && model === "acme/mk1", `the footer: ${state} | ${model}`);
  assert.strictEqual(await ev(`document.querySelector(${JSON.stringify(light("dev"))}).getAttribute("aria-current")`), "page");
  // One stream, the open Run's, though two Agents show lit: after a poll of the lights it is still the only one.
  assert.deepStrictEqual([eventRequests, openStreams.size], [["/api/runs/8/events"], 1]);
  const polls = listPolls.length;
  for (let i = 0; i < 80 && listPolls.length === polls; i++) await sleep(100);
  assert(listPolls.length > polls, "the lights polled");
  assert.deepStrictEqual([eventRequests, openStreams.size], [["/api/runs/8/events"], 1], "no light opens a stream");
  // A live Run is polled: its cost rising shows in the footer without a reload.
  cost8 = 0.5;
  await until(`[...document.querySelectorAll(".pi-footer-row span")].some((s) => s.innerText.endsWith("· $0.50"))`, "the footer following the cost");
  // Each step flares the open Run's Agent's light, and no other: still before a step, then lit on dev only. The steps also show in the pane, boxes shaded by how they went.
  await sleep(1300);
  assert.deepStrictEqual(Object.values(await flaring()).filter(Boolean), [], "no flare without a step");
  emit(8, 3, tool("t2", "make", lines8));
  await until(`document.querySelector('a[aria-label^="dev,"] .dot').getAnimations().length > 0`, "dev's light flaring");
  assert.deepStrictEqual(Object.entries(await flaring()).filter(([, n]) => n).map(([a]) => a), ["dev"], "only the open Run's Agent flares");
  emit(8, 4, tool("t3", "false", "boom", true));
  await until(`!!document.querySelector(".pi-tool.err")`, "an error box");
  const shades = [await background(".pi-tool.pending"), await background(".pi-tool.ok"), await background(".pi-tool.err")];
  assert(new Set(shades).size === 3 && !shades.includes("rgba(0, 0, 0, 0)"), `a shade each: ${shades}`);
  // The last 5 lines of output, all of them once clicked.
  const out = () => ev(`document.querySelector(".pi-tool.ok .pi-out").innerText`);
  assert.strictEqual(await out(), `... (3 earlier lines, click to expand)\n${lines8.split("\n").slice(3).join("\n")}`);
  await ev(`document.querySelector(".pi-tool.ok").click()`);
  await until(`document.querySelector(".pi-tool.ok .pi-out").innerText === ${JSON.stringify(lines8)}`, "the whole output");
  // Leaving the Run (on the line: a page load would leave closing to the browser) closes its stream.
  await submit("run 9");
  await until(`location.pathname === "/runs/9"`, "run 9");
  for (let i = 0; i < 50 && openStreams.size; i++) await sleep(100);
  assert.strictEqual(openStreams.size, 0, "the stream closed with the pane");

  // A finished Run: no stream, no cancel; its saved transcript, the exit reason and the cost.
  await paneIn("Fixed it.");
  assert.deepStrictEqual(eventRequests, ["/api/runs/8/events"], "no stream for a finished Run");
  // The Agent's text is Markdown here too, and raw HTML in it is text, not an element.
  assert.strictEqual(await ev(`document.querySelector(".pi-asst strong").innerText`), "Fixed");
  assert.strictEqual(await ev(`document.querySelectorAll(".pi img, .pi script, .pi [onerror]").length`), 0);
  assert((await ev(`document.querySelector(".pi-asst").textContent`)).includes('<img src=x onerror="window.pwned=4">'));
  assert.strictEqual(await ev("typeof window.pwned"), "undefined");
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".pi-tool")].map((t) => t.className.replace("pi-tool ", ""))`), ["ok", "ok", "err", "pending"]);
  assert.strictEqual(await ev(`document.querySelector(".pi-readonly button")`), null, "no cancel on a finished Run");
  assert.strictEqual(await ev(`document.querySelector(".pi-readonly").innerText`), "Finished. A Task Run takes no messages.");
  assert((await paneText()).includes("ended completed"), "the exit reason");
  assert.strictEqual((await footer())[0].replace(/ · \S+( \S+)? · /, " · D · "), "succeeded · D · $0.01");
  // An expired transcript says so (ticket 36), and the exit reason is still there.
  await open("/runs/10");
  await paneIn("Transcript expired after 45 days.");
  assert.strictEqual(await ev(`document.querySelectorAll(".pi-tool").length`), 0);
  assert((await paneText()).includes("ended completed"));
  // A Run there is none of is said so, and `close` goes to the Runs.
  await open("/runs/9999");
  await paneIn("No Task Run #9999 in this Ferro.");
  await open("/runs/9");
  await paneIn("Fixed it.");
  await ev(`document.querySelector(".pi-close").click()`);
  await until(`location.pathname === "/runs" && !!document.querySelector(".runs h1")`, "close to the Runs");

  // A Chat Run is only ever its Conversation: its id on the line, and an old /runs/<id> link, both end at /chat/1; the URL is replaced (one history entry), and
  // no stream opens for the Run (the Conversation has its own). The command asks the API, not the cache: Run 9, seen already, is now a Chat Run.
  await open("/agents/pa");
  await submit("run 20");
  await until(`location.pathname === "/chat/1"`, "run 20 to its Conversation");
  await text("earlier reply");
  await open("/chat/1");
  await cdp("Page.resetNavigationHistory", {}); // the browser keeps at most 50 entries, so a count would stop moving
  const entries = await ev("history.length");
  await cdp("Page.navigate", { url: `${base}/runs/20` });
  await until(`location.pathname === "/chat/1" && document.body.innerText.includes("earlier reply")`, "the old link to the Conversation");
  assert.strictEqual(await ev("history.length"), entries + 1, "the URL was replaced, not added to");
  assert(!eventRequests.includes("/api/runs/20/events"), "no stream for a Chat Run");
  await open("/agents/pa");
  run9Chat = true;
  await submit("run 9");
  await until(`location.pathname === "/chat/1"`, "run 9, now a Chat Run, to its Conversation");
  run9Chat = false;

  // `run cancel`: asks on the line, in the output area, and the line is then in a [y/N] state. The default declines, and so does any other answer, or none.
  const question = (id) => `cancel Task Run ${id}? Its processes stop; while its item stays assigned, the next sweep starts a fresh one. [y/N]`;
  await open("/runs/8");
  await paneIn("Reading the code.");
  await submit("run cancel 8");
  await outputHas(question(8));
  assert.strictEqual(await lineValue(), "", "the line is clear for the answer");
  await key("n", { text: "n" });
  assert((await output()).includes("[y/N]"), "the question stays while the answer is typed");
  await enter();
  await outputHas("declined");
  assert(!(await output()).includes("[y/N]"));
  for (const answer of ["yes", "home", "ye"]) {
    await submit("run cancel 8");
    await outputHas("[y/N]");
    await submit(answer);
    await outputHas("declined");
    assert.strictEqual(await pathname(), "/runs/8", `${answer} declines and goes nowhere`);
  }
  await submit("run cancel 8");
  await outputHas("[y/N]");
  await enter();
  await outputHas("declined");
  await enter(); // nothing is asked now: an Enter on its own does nothing
  await sleep(200);
  assert.deepStrictEqual(cancels, [], "declined: nothing posted");
  noDialogs();
  // Only `y`, then Enter, POSTs. Everything shown is refreshed at once: the Run's state, and dev's light, without waiting for the next poll (synced to just after one).
  const polled = listPolls.length;
  for (let i = 0; i < 80 && listPolls.length === polled; i++) await sleep(100);
  await submit("run cancel 8");
  await outputHas("[y/N]");
  await submit("y");
  await outputHas("cancelled Task Run 8");
  assert.deepStrictEqual(cancels, ["/api/runs/8/cancel"]);
  await paneIn("cancelled · ");
  assert.strictEqual(await ev(`document.querySelector(".pi-readonly button")`), null, "no cancel control once it ended");
  assert((await paneText()).includes("ended cancelled by the Operator"));
  await until(`!!document.querySelector('a[aria-label="dev, implementer: idle"]')`, "dev's light idle");
  assert(listPolls.some((t) => t > cancelAt[0] && t - cancelAt[0] < 1500), "the lights were refreshed right after the cancel");
  for (let i = 0; i < 50 && openStreams.size; i++) await sleep(100);
  assert.strictEqual(openStreams.size, 0, "its stream closed");
  // Refused, with nothing asked: a finished Run, one that is not there, a Chat Run, no id. An Enter after it posts nothing.
  for (const [command, error] of [["run cancel 9", "run cancel: Task Run 9 has ended (succeeded)"], ["run cancel 8", "run cancel: Task Run 8 has ended (cancelled)"], ["run cancel 9999", "run cancel: no Task Run 9999"],
    ["run cancel 20", "run cancel: Run 20 is a Chat Run, not a Task Run"], ["run cancel", "run cancel: usage: run cancel <id>"]]) {
    await submit(command);
    await outputHas(error);
    assert(!(await output()).includes("[y/N]"), `${command} asks nothing`);
    await submit("y");
    await sleep(100);
  }
  assert.deepStrictEqual(cancels, ["/api/runs/8/cancel"], "nothing more was posted");
  await submit("help");
  await outputHas("run cancel <id>");
  // The pane's cancel control puts the same question on the line (and the line has focus for the answer); declining posts nothing, `y` cancels. No dialog opens.
  await open("/runs/13");
  await until(`!!document.querySelector(".pi-cancel")`, "the cancel control");
  await ev(`document.querySelector(".pi-cancel").click()`);
  await outputHas(question(13));
  assert.strictEqual(await ev(`document.activeElement === document.querySelector(${JSON.stringify(LINE)})`), true, "the line is focused");
  await enter();
  await outputHas("declined");
  assert.deepStrictEqual(cancels, ["/api/runs/8/cancel"]);
  await ev(`document.querySelector(".pi-cancel").click()`);
  await outputHas(question(13));
  await submit("y");
  await outputHas("cancelled Task Run 13");
  assert.deepStrictEqual(cancels, ["/api/runs/8/cancel", "/api/runs/13/cancel"]);
  await paneIn("cancelled · ");
  assert.strictEqual(await ev(`document.querySelector(".pi-cancel")`), null);
  noDialogs();
  paneRuns = false;

  // The shell keys (ticket command-line-ui/09). Tab completes the common prefix of what can come next, a second Tab with nothing more to complete lists the candidates under
  // the prompt as a listbox, and each further Tab walks them. ↑/↓ walk the commands run before, kept across a reload; Ctrl-C clears the line, Esc clears the output and leaves it.
  // On a coarse pointer a `⇥` button does Tab. The Agents the half-typed line names come up in the tree, and the rest dim.
  liveBoss = true; paused = false; // Run 11 (boss) is live, Run 12 (dev) failed, only nap is paused
  const tab = () => key("Tab", { code: "Tab", windowsVirtualKeyCode: 9 });
  const escape = () => key("Escape", { code: "Escape", windowsVirtualKeyCode: 27 });
  const up = () => key("ArrowUp", { code: "ArrowUp", windowsVirtualKeyCode: 38 });
  const down = () => key("ArrowDown", { code: "ArrowDown", windowsVirtualKeyCode: 40 });
  const ctrlC = () => key("c", { code: "KeyC", windowsVirtualKeyCode: 67, modifiers: 2 });
  const lineIs = (v) => until(`document.querySelector(${JSON.stringify(LINE)}).value === ${JSON.stringify(v)}`, `the line to read ${v}`);
  const options = () => ev(`[...document.querySelectorAll('output [role="option"]')].map((o) => o.textContent)`);
  const listed = (words) => until(`JSON.stringify([...document.querySelectorAll('output [role="option"]')].map((o) => o.textContent)) === ${JSON.stringify(JSON.stringify(words))}`, `the list ${words}`);
  const ready = async () => (await open("/"), await until(`!!document.querySelector(${JSON.stringify(light("constructor"))})`, "the tree"));
  // A Tab that completes: the line reads `to`, and nothing is listed. A double Tab: the line stays, and the candidates are listed.
  const completes = async (typedText, to) => { await typed(typedText); await tab(); await lineIs(to); assert.deepStrictEqual(await options(), [], `${typedText}: no list`); };
  const lists = async (typedText, words, stays = typedText) => { await typed(typedText); await tab(); await tab(); await listed(words); assert.strictEqual(await lineValue(), stays, `${typedText}: the line stays`); };
  await ready();
  // A command, with its prefix first (agent, agents), then the list; a lone candidate gets a space.
  await typed("ag");
  await tab();
  await lineIs("agent");
  assert.deepStrictEqual(await options(), [], "the first Tab only completes");
  await tab();
  await listed(["agent", "agents"]);
  // The list is a listbox: the line is its combobox, controlling it, and the highlighted option is the line's aria-activedescendant. None is highlighted until a Tab walks to it.
  const aria = () => ev(`(() => { const l = document.querySelector(${JSON.stringify(LINE)}), box = document.querySelector('output [role="listbox"]'); return { role: l.getAttribute("role"), expanded: l.getAttribute("aria-expanded"), controls: l.getAttribute("aria-controls") === box?.id, active: l.getAttribute("aria-activedescendant") && document.getElementById(l.getAttribute("aria-activedescendant"))?.textContent, selected: [...box.querySelectorAll('[role="option"]')].filter((o) => o.getAttribute("aria-selected") === "true").map((o) => o.textContent) }; })()`);
  assert.deepStrictEqual(await aria(), { role: "combobox", expanded: "true", controls: true, active: null, selected: [] });
  await tab();
  await lineIs("agent");
  assert.deepStrictEqual(await aria(), { role: "combobox", expanded: "true", controls: true, active: "agent", selected: ["agent"] });
  await tab();
  await lineIs("agents");
  assert.deepStrictEqual(await aria(), { role: "combobox", expanded: "true", controls: true, active: "agents", selected: ["agents"] });
  await tab();
  await lineIs("agent"); // round again
  await key("x", { text: "x" });
  assert.deepStrictEqual([await options(), await ev(`document.querySelector(${JSON.stringify(LINE)}).getAttribute("aria-expanded")`), await ev(`document.querySelector(${JSON.stringify(LINE)}).hasAttribute("aria-activedescendant")`)], [[], "false", false], "a key closes the list");
  // A click on an option takes it.
  await lists("ru", ["run", "runs"], "run"); // `ru` first completes to `run`
  await ev(`[...document.querySelectorAll('output [role="option"]')].find((o) => o.textContent === "runs").click()`);
  await lineIs("runs");
  assert.deepStrictEqual(await options(), []);
  await completes("hel", "help ");
  await completes("help ru", "help run");
  await lists("help ru", ["run", "runs"], "help run"); // `help ru` completed to `help run`, which two commands start with
  // A subcommand, and the Agent or Run it takes beside it.
  await completes("run ca", "run cancel ");
  await lists("run ", ["cancel", "11", "12"]);
  await completes("agent unp", "agent unpause ");
  // A flag: its prefix, the list of all, and not one already given.
  await completes("runs --st", "runs --state ");
  await lists("runs --", ["--agent", "--state", "--repo", "--trigger", "--item", "--before"]);
  await lists("runs --state failed --", ["--agent", "--repo", "--trigger", "--item", "--before"]);
  await completes("chats ", "chats --agent ");
  // Each kind of value. A state or trigger:
  await completes("runs --state ru", "runs --state running ");
  await lists("runs --state ", ["starting", "running", "succeeded", "failed", "timed_out", "cancelled", "interrupted"]);
  await lists("runs --state s", ["starting", "succeeded"], "runs --state s");
  await completes("runs --trigger rev", "runs --trigger review ");
  await lists("runs --trigger ", ["issue", "review", "rework", "resolve"]);
  // An Agent: any for --agent; only the chatable ones for `chat` and `memory`; only the paused ones for `agent unpause`.
  await completes("runs --agent n", "runs --agent nap ");
  await lists("chats --agent ", ["boss", "dev", "pa", "nap", "sick", "ok", "constructor", "valueOf"]);
  await lists("chat ", ["boss", "dev"]);
  await completes("chat d", "chat dev ");
  await lists("memory ", ["boss", "dev"]);
  await completes("memory b", "memory boss ");
  await completes("agent unpause ", "agent unpause nap ");
  await completes("agent unpause n", "agent unpause nap ");
  await lists("agent ", ["unpause", "boss", "dev", "pa", "nap", "sick", "ok", "constructor", "valueOf"]);
  // A repository seen in recent Runs, for --repo and --item (which goes on to the number).
  await completes("runs --repo f", "runs --repo ferro/r ");
  await completes("runs --item f", "runs --item ferro/r#");
  // A live Task Run id for `run cancel` (11 is live, 12 is not); the Run ids seen recently for `run`.
  await completes("run cancel ", "run cancel 11 ");
  await lists("run 1", ["11", "12"]);
  // Nothing to offer: a message, an id, a second Agent. Tab does nothing, twice over.
  for (const t of ["chat dev hello wor", "chat dev ", "run 11 ", "zzz ", "runs --bogus ", "runs --before "]) {
    await typed(t); await tab(); await tab(); await sleep(100);
    assert.deepStrictEqual([await lineValue(), await options()], [t, []], `${t}: Tab does nothing`);
  }
  // In the middle of the line the word under the caret is the one completed.
  await typed("runs --st --agent dev");
  await ev(`document.querySelector(${JSON.stringify(LINE)}).setSelectionRange(9, 9)`);
  await tab();
  await lineIs("runs --state --agent dev");
  // Tab leaves the focus where it was.
  assert.strictEqual(await ev(`document.activeElement === document.querySelector(${JSON.stringify(LINE)})`), true);

  // History: ↑/↓ walk the commands run before without the same one twice running, bringing back what was being typed when they come back down, and it survives a reload.
  await submit("agents");
  await submit("home");
  await submit("home");
  await typed("dra");
  await up(); await lineIs("home");
  await up(); await lineIs("agents");
  await down(); await lineIs("home");
  await down(); await lineIs("dra");
  await ready(); // a reload
  await typed("");
  await up(); await lineIs("home");
  await up(); await lineIs("agents");
  // The last 200 are kept, in local storage, and the oldest goes.
  await ev(`localStorage.setItem("ferro.history", JSON.stringify(Array.from({ length: 200 }, (_, i) => "c" + i)))`);
  await ready();
  await submit("home");
  assert.deepStrictEqual(await ev(`(h => [h.length, h[0], h.at(-1)])(JSON.parse(localStorage.getItem("ferro.history")))`), [200, "c1", "home"]);
  // Storage that is not there (here: refusing every access) leaves the history in memory alone, for as long as the page lives.
  const nostore = (await cdp("Page.addScriptToEvaluateOnNewDocument", { source: `Object.defineProperty(window, "localStorage", { get() { throw new Error("denied"); } })` })).result.identifier;
  await ready();
  await submit("agents");
  await submit("home");
  await typed("");
  await up(); await lineIs("home");
  await up(); await lineIs("agents");
  await cdp("Page.removeScriptToEvaluateOnNewDocument", { identifier: nostore });
  await ready();

  // Ctrl-C clears the line (and the output with it); Esc clears the output and leaves the line, with what was typed still in it. With text selected in the line it is
  // the browser's copy, and clears nothing (ticket command-line-ui/09a).
  await submit("zzz");
  await outputHas("no such command: zzz");
  await ev(`document.querySelector(${JSON.stringify(LINE)}).select()`);
  await ctrlC();
  await sleep(200);
  assert.strictEqual(await lineValue(), "zzz", "Ctrl-C with a selection leaves the line");
  assert((await output()).includes("no such command: zzz"), "and the output");
  await ev(`(l => l.setSelectionRange(3, 3))(document.querySelector(${JSON.stringify(LINE)}))`);
  assert.strictEqual(await lineValue(), "zzz");
  await ctrlC();
  await lineIs("");
  assert.strictEqual(await output(), "");
  assert.strictEqual(await ev(`document.activeElement === document.querySelector(${JSON.stringify(LINE)})`), true, "Ctrl-C stays on the line");
  await submit("zzz");
  await outputHas("no such command: zzz");
  await escape();
  await until(`document.querySelector("output").innerText === "" && document.activeElement !== document.querySelector(${JSON.stringify(LINE)})`, "Esc to clear the output and leave the line");
  assert.strictEqual(await lineValue(), "zzz");
  // The output covers the lights under it until it is cleared: after `help` a click on a light lands on the output, and after Esc on the light.
  await submit("help");
  await outputHas("help [command]");
  const where = await ev(`(() => { const r = document.querySelector(${JSON.stringify(light("boss"))}).querySelector(".dot").getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
  const topAt = () => ev(`(e => e.closest("output") ? "output" : e.closest("a.node")?.getAttribute("aria-label"))(document.elementFromPoint(${where[0]}, ${where[1]}))`);
  assert.strictEqual(await topAt(), "output", "help covers boss's light");
  await escape();
  await until(`document.querySelector("output").innerText === ""`, "the help cleared");
  assert.strictEqual(await topAt(), "boss, Lead planner: working", "the light is under the pointer once the output is gone");
  for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x: where[0], y: where[1], button: "left", clickCount: 1 });
  await until(`location.pathname === "/agents/boss"`, "a click on the light after Esc");
  // Esc also withdraws a pending `[y/N]`: the next Enter is a command of its own, not the answer, and nothing was posted.
  paused = true; // pa has to be paused to be asked about
  const before = unpauses.length;
  await submit("agent unpause pa");
  await outputHas("unpause pa? It may spend up to its daily cost cap again from now. [y/N]");
  await escape();
  await until(`document.querySelector("output").innerText === ""`, "the question withdrawn");
  await submit("y");
  await outputHas("ferro: no such command: y");
  assert.strictEqual(unpauses.length, before, "nothing posted");
  await submit("agent unpause pa");
  await outputHas("[y/N]");
  await ctrlC();
  await until(`document.querySelector("output").innerText === ""`, "the question withdrawn by Ctrl-C");
  paused = false;

  // Live hinting: the Agents the half-typed line names come up in the tree, with their link to their manager, and the rest dim. A line naming nobody changes nothing.
  await ready();
  const hinted = async (names) => until(`JSON.stringify([...document.querySelectorAll("a.node.hint")].map((a) => a.getAttribute("aria-label").split(",")[0]).sort()) === ${JSON.stringify(JSON.stringify(names))}`, `${names} lit by ${await lineValue()}`);
  const looks = () => ev(`Object.fromEntries([...document.querySelectorAll("a.node")].map((a) => [a.getAttribute("aria-label").split(",")[0], getComputedStyle(a).opacity]))`);
  const links = () => ev(`[...document.querySelectorAll(".canvas path")].map((p) => [p.classList.contains("hint"), getComputedStyle(p).opacity])`);
  const nobody = async (t) => { await typed(t); await sleep(150); assert.strictEqual(await ev(`document.querySelectorAll("a.node.hint").length`), 0, `${t}: nobody lit`); assert(Object.values(await looks()).every((o) => o === "1"), `${t}: nothing dimmed`); };
  await nobody("");
  // An Agent argument.
  await typed("agent dev");
  await hinted(["dev"]);
  const dim = await looks();
  assert.deepStrictEqual(Object.entries(dim).filter(([, o]) => o === "1").map(([n]) => n), ["dev"], "the others dim");
  assert(Object.entries(dim).filter(([n]) => n !== "dev").every(([, o]) => +o < 0.5));
  const devLeft = await ev(`parseFloat(document.querySelector(${JSON.stringify(light("dev"))}).style.left)`);
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".canvas path.hint")].map((p) => p.getAttribute("d").includes("H" + ${devLeft} + " "))`), [true], "the link of dev to its manager");
  const paths = await links();
  assert(paths.filter(([h]) => !h).every(([, o]) => +o < 1) && paths.filter(([h]) => h).every(([, o]) => +o === 1) && paths.some(([h]) => h), "the other links dim");
  await typed("chat boss hello there"); await hinted(["boss"]);
  await typed("agent unpause nap"); await hinted(["nap"]);
  await typed("runs --agent dev --state running"); await hinted(["boss", "dev"]); // dev by name, boss by the state its Run 11 is in
  await typed("agent bo"); await sleep(150);
  assert.strictEqual(await ev(`document.querySelectorAll("a.node.hint").length`), 0, "a half-typed name names nobody yet");
  // A typed Run id's Agent (11 is boss's, 12 dev's).
  await typed("run 11"); await hinted(["boss"]);
  await typed("run cancel 12"); await hinted(["dev"]);
  // The Agents with Runs in a typed state, or on a typed item.
  await typed("runs --state running"); await hinted(["boss"]);
  await typed("runs --state failed"); await hinted(["dev"]);
  await typed("runs --item ferro/r#12"); await hinted(["dev"]);
  await typed("runs --item ferro/r#11 --state failed"); await hinted(["boss", "dev"]);
  await nobody("runs --state cancelled"); // a state no Run is in
  await nobody("runs --state");
  await nobody("zzz");
  await nobody("home");
  // Clearing the line puts the tree back.
  await typed("agent dev"); await hinted(["dev"]);
  await ctrlC();
  await hinted([]);
  assert(Object.values(await looks()).every((o) => o === "1"));

  // On a coarse pointer a `⇥` button at the end of the line does what Tab does; on a fine one it is not there.
  assert.strictEqual(await ev(`getComputedStyle(document.querySelector("button.tab")).display`), "none", "no ⇥ with a fine pointer");
  await cdp("Emulation.setDeviceMetricsOverride", { width: 400, height: 800, deviceScaleFactor: 1, mobile: true });
  await cdp("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
  await ready();
  assert.strictEqual(await ev(`matchMedia("(pointer: coarse)").matches`), true);
  assert.strictEqual(await ev(`document.querySelector("button.tab").innerText`), "⇥");
  const tabAt = await ev(`(() => { const r = document.querySelector("button.tab").getBoundingClientRect(), l = document.querySelector(${JSON.stringify(LINE)}).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, after: r.left >= l.right - 1 }; })()`);
  assert.strictEqual(tabAt.after, true, "at the end of the line");
  const tap = async () => { for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x: tabAt.x, y: tabAt.y, button: "left", clickCount: 1 }); };
  await typed("ag");
  await tap();
  await lineIs("agent");
  assert.strictEqual(await ev(`document.activeElement === document.querySelector(${JSON.stringify(LINE)})`), true, "the line keeps the focus (and the phone its keyboard)");
  await tap();
  await listed(["agent", "agents"]);
  await tap();
  await lineIs("agent");
  assert.strictEqual(await ev(`document.querySelector("button.tab").getAttribute("aria-label")`), "Complete (Tab)");
  await cdp("Emulation.setTouchEmulationEnabled", { enabled: false });
  await cdp("Emulation.clearDeviceMetricsOverride", {});

  // Under 760px: one column, the line, the tree (fitting), the answer, the ticker, and no sideways scroll of the page.
  await cdp("Emulation.setDeviceMetricsOverride", { width: 400, height: 800, deviceScaleFactor: 1, mobile: false });
  await open("/agents/pa");
  const tops = await Promise.all([LINE, '[aria-label="Agents"]', "main", "footer"].map(async (sel) => (await rect(sel))[1]));
  assert(tops.every((t, i) => !i || t > tops[i - 1]), `one column in order: ${tops}`);
  assert.strictEqual(await ev("document.documentElement.scrollWidth <= innerWidth"), true);
  assert.strictEqual(await ev(`(e => e.scrollWidth <= e.clientWidth)(document.querySelector('[aria-label="Agents"]'))`), true);
  // A tree of 15 Agents still fits that column: the zoom follows the width of the tree, not three fixed steps.
  bigTree = true;
  await open("/");
  await until(`!!document.querySelector(${JSON.stringify(light("dev34"))})`, "the tree of 15 Agents");
  assert.strictEqual(await ev("document.documentElement.scrollWidth <= innerWidth"), true, "15 Agents: no sideways scroll of the page");
  assert.strictEqual(await ev(`(e => e.scrollWidth <= e.clientWidth)(document.querySelector('[aria-label="Agents"]'))`), true, "15 Agents: the tree fits its box");
  assert.deepStrictEqual(await ev(`["dev11", "dev34"].map((n) => { const r = document.querySelector('a[aria-label^="' + n + ',"]').getBoundingClientRect(); return r.left >= 0 && r.right <= innerWidth; })`), [true, true], "15 Agents: the outer lights are on screen");
  // The page then grows a vertical scrollbar (more to say in the answer than the viewport holds), which narrows the tree's box without a resize of the window: it fits again.
  await ev(`document.querySelector("main").style.minHeight = "2000px"`);
  assert.strictEqual(await ev("document.documentElement.scrollHeight > innerHeight"), true, "the page scrolls");
  await sleep(300);
  assert.strictEqual(await ev(`(e => e.scrollWidth <= e.clientWidth)(document.querySelector('[aria-label="Agents"]'))`), true, "15 Agents: the tree fits its box beside the page's scrollbar");
  bigTree = false;
  await cdp("Emulation.clearDeviceMetricsOverride", {});

  // A lapsed session (ticket command-line-ui/10): a 401 from any API call, a poll or a POST, sends the page to the Gitea login. `logout` ends the Ferro's session with a POST,
  // then goes to Gitea's sign-out; there is no signed-out page.
  for (const [method, go] of [["GET", async () => {}], ["POST", () => submit("chat dev hello")]]) {
    await open("/");
    left.length = 0;
    lapsed = method;
    await go();
    await until(`location.pathname === "/auth/login"`, `${method} 401 to the login`);
    lapsed = null;
    assert(left.includes("GET /auth/login"), `${method}: the login was asked for`);
    assert.strictEqual(lastLogin, "/auth/login?next=%2F", `${method}: the login returns to the page`);
  }
  await open("/");
  left.length = 0;
  await submit("logout");
  await until(`location.pathname === "/gitea/user/logout"`, "Gitea's sign-out");
  assert.deepStrictEqual(left, ["POST /auth/logout", "GET /gitea/user/logout"], "the Ferro's logout, then Gitea's");
  // A poll that is out when `logout` ends the session finds it gone and answers 401 while the page is on its way to Gitea's sign-out (which takes a moment to answer):
  // that 401 must not send the page to the login, which would replace the sign-out and, Gitea's session being live, sign the Operator straight back in (ticket 11a).
  await open("/");
  holdAgents = true;
  for (let i = 0; !heldAgents.length && i < 100; i++) await sleep(100);
  assert(heldAgents.length, "a poll of /api/agents is out");
  left.length = 0;
  leaveDelay = 1500;
  await submit("logout");
  for (let i = 0; !left.includes("POST /auth/logout") && i < 100; i++) await sleep(50);
  await sleep(100);
  heldAgents.splice(0).forEach((r) => r.writeHead(401).end());
  holdAgents = false;
  await until(`location.pathname === "/gitea/user/logout"`, "Gitea's sign-out, after a poll's 401");
  assert.deepStrictEqual(left, ["POST /auth/logout", "GET /gitea/user/logout"], "no request for the login after the logout");
  leaveDelay = 0;
  // `sign out` in the top bar does what `logout` does.
  await open("/");
  left.length = 0;
  await ev(`[...document.querySelectorAll("header.top button")].find((b) => b.textContent === "sign out").click()`);
  await until(`location.pathname === "/gitea/user/logout"`, "Gitea's sign-out, from the top bar");
  assert.deepStrictEqual(left, ["POST /auth/logout", "GET /gitea/user/logout"], "sign out: the Ferro's logout, then Gitea's");
  await open("/");
  await submit("help");
  await outputHas("logout");

  // The palette: base16 Deep Oceanic Next tokens on the root and an explicit background.
  assert.strictEqual(await ev(`getComputedStyle(document.documentElement).getPropertyValue("--field").trim()`), "#001c1f");
  assert.strictEqual(await ev(`getComputedStyle(document.body).backgroundColor`), "rgb(0, 28, 31)");
  console.log("question card: ok");
  proc.kill(); server.close(); process.exit(0);
});
