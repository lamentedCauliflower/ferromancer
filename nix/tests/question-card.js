// The built SPA in headless Chromium (argv: chromium, the built web assets) against a mock API. The chat page: after a "reload" the Run
// is found from the pending question and its stream replays the questions, and each kind of card is answered through the page itself.
// The Agent page (ticket 44): an unpaused Agent has no Unpause button; a paused one has it, declining the confirmation posts nothing, and confirming POSTs to
// the Agent's unpause URL and the page then shows it unpaused, with the last unpause (who, when).
// The header's Escalation count (ticket 45): the figures render and each links to its assigned-to-me view in Gitea.
// The Conversation list and history (ticket 54): every Conversation, newest first with its title, and opening one shows its session's messages
// and tool calls rendered as the live chat renders them.
// The Chat Memory editor (ticket 58): the Agent page loads a chatable Agent's memory with its byte counter and when and in which Conversation it last
// changed, a save PUTs the whole text and the last change then names the Operator, and over the cap the counter says so and Save sends nothing.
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
  q("q4", "confirm", "Already done?", [], { confirmed: false }), q("q5", "choice", "Skip this?", ["a"]),
];
const conversation = (id, title, updated_at) => ({ id, agent: "dev", title, created_at: "2026-01-01T00:00:00Z", updated_at });
const conversations = [conversation(1, "earlier hello", "2026-01-02T00:00:00Z"), conversation(2, "an older question", "2026-01-01T00:00:00Z")];
const history = [
  { type: "message", role: "user", text: "earlier hello" },
  { type: "message", role: "assistant", text: "earlier reply" },
  { type: "tool_call", id: "c1", name: "bash", args: { command: "id" }, result: "root\n", is_error: false },
  { type: "tool_call", id: "c2", name: "memory", args: { content: "# Notes\ntabs, not spaces" }, result: "Memory saved.", is_error: false },
];
// Chat Memory (ticket 58): the mock's file for the chatable Agent "boss", and every PUT it receives.
const memContent = "# Notes\ntabs, not spaces";
let memory = { content: memContent, max_bytes: 16384, last_change: { at: 1767225600, conversation: 2, actor: null } };
const memPuts = [];
const posts = {}; // question id to the bodies posted for it
const cancels = [], cancelAt = []; // every POST to a Run's cancel URL, and when
// The Task Run pane (ticket command-line-ui/05). Runs 8 and 13 are live until cancelled (by `run cancel` and by the pane's control), 9 is finished with a
// transcript, 10 has an expired one, 20 is a Chat Run of Conversation 1. `paneRuns` puts Run 8 in the latest Runs, so dev's light is lit until it is cancelled.
let paneRuns = false, run9Chat = false;
const runState = { 8: "running", 13: "running" };
const eventRequests = [], openStreams = new Set(), streamsOf = { 8: [], 13: [] }, listPolls = []; // every /events request, the open ones, and each live Run's
const tool = (id, command, result, is_error = false) => ({ type: "tool_call", id, name: "bash", args: { command }, result, is_error });
const say = (role, text) => ({ type: "message", role, text });
const lines8 = Array.from({ length: 8 }, (_, i) => `line ${i + 1}`).join("\n");
const streamed8 = [say("user", "fix the bug in x"), say("assistant", "Reading the code."), tool("t1", "ls", null)]; // what Run 8's stream says on connect
const emit = (id, index, item) => streamsOf[id].filter((r) => openStreams.has(r)).forEach((r) => r.write(`event: item\nid: ${index + 1}\ndata: ${JSON.stringify({ index, item })}\n\n`));
const detail = (id, state) => ({ id, agent: "dev", state, trigger: "issue", repo: "ferro/r", issue: 1, started_at: "2026-01-01T00:00:00Z", ended_at: state === "running" ? null : "2026-01-01T00:01:00Z", exit_reason: null, conversation: null, item_url: "http://x/i", tokens: null, cost: null, transcript: [], transcript_expired: false, retention_days: 30 });
const unpauses = []; // every POST to an Agent's unpause URL
let paused = true; // the mock Agent "pa"'s pause, which the unpause POST lifts
const agent = (name, p, last) => ({ name, role: "implementer", description: "d", reports_to: null, model: "m", chatable: false, healthy: true, reason: null, paused: p, paused_until: p ? "2099-01-01T00:00:00Z" : null, limits: { daily_cost_cap: 1, run_timeout: 60, max_concurrent_runs: null }, spent_today: 2, cap_spent: last ? 0 : 2, last_unpause: last, runs: [] });
const expired = { ...detail(10, "succeeded"), exit_reason: "completed", transcript: null, transcript_expired: true, retention_days: 45 };
const liveRun = (id) => ({ ...detail(id, runState[id]), exit_reason: runState[id] === "cancelled" ? "cancelled by the Operator" : null, transcript: [say("user", "the saved prompt")] });
const run9 = () => ({ ...detail(9, "succeeded"), exit_reason: "completed", cost: 0.0123, conversation: run9Chat ? 1 : null, transcript: [say("user", "fix the bug in x"), say("assistant", "Fixed it.\nSecond line"), tool("t1", "ls", "a\nb"), tool("t2", "make", lines8), tool("t3", "false", "boom", true), tool("t4", "sleep 9", null)] });
const chatRun = { ...detail(20, "running"), trigger: null, repo: null, issue: null, item_url: null, conversation: 1 };
// The command line (ticket command-line-ui/02): the Agents as the tree draws them (boss over nap, sick, dev and pa; ok under "you"), the latest Runs
// (boss has a live one until `liveBoss` is cleared), and a slow Agent page (`slowOk` ms) for the old-view-held check.
let liveBoss = true, slowOk = 0, slowList = false, bigTree = false;
const summary = (name, role, reports_to, extra = {}) => ({ ...agent(name, false, null), role, reports_to, ...extra });
// bigTree: the 15 Agents the layout is for: boss over three leads, each over four implementers.
const bigList = () => [summary("boss", "owner", null), ...[1, 2, 3].flatMap((l) => [summary(`lead${l}`, "planner", "boss"), ...[1, 2, 3, 4].map((i) => summary(`dev${l}${i}`, "implementer", `lead${l}`))])];
const agentList = () => bigTree ? bigList() : [
  summary("boss", "owner", null, { chatable: true, title: "Lead planner" }), summary("dev", "implementer", "boss", { chatable: true, model: "acme/mk1" }), summary("pa", "reviewer", "boss", { paused: paused, paused_until: paused ? "2099-01-01T00:00:00Z" : null }),
  summary("nap", "planner", "boss", { paused: true, paused_until: "2099-01-01T00:00:00Z" }), summary("sick", "planner", "boss", { healthy: false, reason: "no key" }), summary("ok", "implementer", null),
  summary("constructor", "implementer", "ok"), summary("valueOf", "implementer", "constructor"), // names like Object.prototype's members are valid Agent names, as a leaf and as a manager
];
const row = (id, agent, state, trigger) => ({ id, agent, state, trigger, repo: "ferro/r", issue: id, started_at: "2026-01-01T00:00:00Z", ended_at: ["running", "starting"].includes(state) ? null : "2026-01-01T00:01:00Z" });
const runList = () => ({ runs: [row(11, "boss", liveBoss ? "running" : "succeeded", "issue"), row(12, "dev", "failed", "issue"), ...(paneRuns && runState[8] === "running" ? [row(8, "dev", "running", "issue")] : [])], next: null });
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
    if (req.url === "/api/runs?limit=60") listPolls.push(Date.now());
    if (req.url === "/api/conversations") return res.end(JSON.stringify(conversations));
    if (req.url === "/api/conversations/1") return res.end(JSON.stringify({ ...conversations[0], run: 7, history }));
    if (req.url === "/api/agents" && slowList) return setTimeout(() => res.end(JSON.stringify(agentList())), 1500);
    if (req.url === "/api/agents") return res.end(JSON.stringify(agentList()));
    if (req.url === "/api/agents/nobody") return res.writeHead(404).end("no such Agent");
    if (req.url.startsWith("/api/runs?") && req.url.includes("task=true")) return res.end(JSON.stringify(taskPage(req.url)));
    if (req.url === "/api/runs" || req.url.startsWith("/api/runs?")) return res.end(JSON.stringify(runList()));
    if (req.url === "/api/runs/9999") return res.writeHead(404).end("no such Run");
    if (req.url === "/api/runs/99999999999999999999999") return res.writeHead(400).end("invalid id"); // the API's Path<i64> refuses it
    if (req.url === "/api/agents/ok" && slowOk) return setTimeout(() => res.end(JSON.stringify(agent("ok", false, null))), slowOk);
    if (req.url === "/api/escalations") return res.end(JSON.stringify({ issues: 2, pulls: 1 }));
    if (req.url === "/api/runs/7/events") {
      res.writeHead(200, { "content-type": "text/event-stream" });
      return items.forEach((item, index) => res.write(`event: item\nid: ${index + 1}\ndata: ${JSON.stringify({ index, item })}\n\n`)); // left open, like a live Run
    }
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
    if (req.url === "/api/agents/boss") return res.end(JSON.stringify({ ...agent("boss", false, null), chatable: true }));
    if (req.url === "/api/agents/boss/memory" && req.method === "GET") return res.end(JSON.stringify(memory));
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
setTimeout(() => (console.error("timeout"), proc?.kill(), process.exit(1)), 90000);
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

  // confirm() blocks the page until the dialog is answered: record the question and answer as `accept` says.
  const dialogs = []; let accept = false;
  ws.addEventListener("message", m => { const r = JSON.parse(m.data); if (r.method === "Page.javascriptDialogOpening") { dialogs.push(r.params.message); cdp("Page.handleJavaScriptDialog", { accept }); } });
  await cdp("Page.enable", {});
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/chat` });
  // The list: both Conversations, each linked by its title, in the API's order (the newest activity first).
  await text("an older question");
  assert((await ev("document.body.innerText")).indexOf("earlier hello") < (await ev("document.body.innerText")).indexOf("an older question"));
  assert.strictEqual(await ev(`[...document.querySelectorAll("a")].filter(a => a.textContent === "earlier hello").map(a => a.getAttribute("href"))[0]`), "/chat/1");
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/chat/1` });
  // Its history from the session file, rendered like the live chat, and no error about loading it.
  for (const t of ["earlier hello", "earlier reply"]) await text(t);
  await text("bash");
  // A Chat Memory change is a visible event of the Conversation, not just another tool call (ticket 58).
  await text("Chat Memory updated");
  await text("Memory saved.");
  assert(!(await ev("document.body.innerText")).includes("Could not load the Conversation"));
  for (const t of ["Which colour?", "Sure?", "Your name?", "Already done?", "Skip this?"]) await text(t);
  // The header's Escalation count (ticket 45): the open items assigned to the Operator, each figure linking to its assigned-to-me view in Gitea.
  const href = async (t) => ev(`(() => { const a = [...document.querySelectorAll("a")].find(a => a.textContent.trim() === ${JSON.stringify(t)}); return a?.getAttribute("href") ?? null; })()`);
  await until(`[...document.querySelectorAll("a")].some(a => a.textContent.trim() === "Escalated issues: 2")`, "the Escalation count");
  assert.strictEqual(await href("Escalated issues: 2"), "/gitea/issues?type=assigned&state=open");
  assert.strictEqual(await href("Escalated pull requests: 1"), "/gitea/pulls?type=assigned&state=open");
  // A question the stream says is answered is read-only: no buttons, the answer shown.
  assert.strictEqual(await ev(`(() => { let e = [...document.querySelectorAll("*")].find(x => !x.children.length && x.textContent === "Already done?"); return e.parentElement.innerText + "|" + e.parentElement.querySelectorAll("button").length })()`), "Already done?\nAnswer: No|0");

  // A choice cannot be submitted before one is picked.
  assert.strictEqual(await ev(disabled(button("Which colour?", "Answer"))), true);
  await ev(`${card("Which colour?")}.querySelector('input[value="blue"]').click()`);
  await click("Which colour?", "Answer");
  await text("Answer: blue");
  assert.deepStrictEqual(posts.q1, [{ value: "blue" }]);

  // A 409 says so and leaves the card closed.
  await click("Sure?", "Yes");
  await text("Already answered");
  assert.deepStrictEqual(posts.q2, [{ confirmed: true }]);
  await until(disabled(button("Sure?", "No")), "No disabled");

  // Free text.
  await ev(`(() => { const t = ${card("Your name?")}.querySelector("textarea"); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(t, "Ada"); t.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  await click("Your name?", "Answer");
  await text("Answer: Ada");
  assert.deepStrictEqual(posts.q3, [{ value: "Ada" }]);

  await click("Skip this?", "Cancel");
  await text("Answer: Cancelled");
  assert.deepStrictEqual(posts.q5, [{ cancelled: true }]);
  assert(!posts.q4, "an answered card posts nothing");

  // The Agent page: no button unless paused; declining posts nothing; confirming POSTs and the page shows it unpaused with who unpaused it.
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/agents/ok` });
  await text("Last unpause: -");
  assert.strictEqual(await ev(`[...document.querySelectorAll("button")].some(b => b.textContent === "Unpause")`), false);
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/agents/pa` });
  const unpause = `[...document.querySelectorAll("button")].find(b => b.textContent === "Unpause")`;
  await until(`!!(${unpause})`, "Unpause");
  accept = false;
  await ev(`${unpause}.click()`);
  assert.strictEqual(dialogs.length, 1);
  assert.deepStrictEqual(unpauses, [], "declined: nothing posted");
  accept = true;
  await ev(`${unpause}.click()`);
  await text("Last unpause: op,");
  await until(`!(${unpause})`, "the button gone");
  assert.strictEqual(dialogs.length, 2);
  assert.deepStrictEqual(unpauses, ["/api/agents/pa/unpause"]);
  // The Chat Memory editor (ticket 58) on a chatable Agent's page: the file as it stands, the counter in bytes, and where and when it last
  // changed. A save PUTs the whole text, and the page then shows the Operator as the last change.
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/agents/boss` });
  await text("Chat Memory");
  await text(`${Buffer.byteLength(memContent)} / 16384 bytes`);
  await text("Last changed:");
  await text("Conversation #2");
  assert.strictEqual(await ev(`document.querySelector("textarea").value`), memContent);
  const setMemory = (t) => ev(`(() => { const a = document.querySelector("textarea"); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(a, ${JSON.stringify(t)}); a.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  const save = `[...document.querySelectorAll("button")].find(b => b.textContent === "Save")`;
  // Over the cap: the counter says so by how much, Save is refused, and nothing reaches the API.
  await setMemory("z".repeat(16385));
  await text("16385 / 16384 bytes");
  await text("Over the cap");
  await until(disabled(save), "Save disabled over the cap");
  await ev(`${save}.click()`);
  await sleep(200);
  assert.deepStrictEqual(memPuts, [], "over the cap: nothing posted");
  // Within it: Save PUTs the whole memory and the page reloads the record, which now names the Operator (and no Conversation).
  const edited = "# Notes\nprefers tabs";
  await setMemory(edited);
  await text(`${Buffer.byteLength(edited)} / 16384 bytes`);
  await until(`!${disabled(save)}`, "Save enabled under the cap");
  await ev(`${save}.click()`);
  await until(`!document.body.innerText.includes("Conversation #2")`, "the last change replaced");
  await text("by the Operator (op)");
  assert.deepStrictEqual(memPuts, [{ content: edited }]);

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
  await until(`[...document.querySelectorAll("tr")].some((r) => r.innerText.includes("boss"))`, "the agents table");
  const cells = (n) => ev(`[...document.querySelectorAll("tr")].find((r) => r.innerText.startsWith(${JSON.stringify(n)})).innerText.split("\\t").map((c) => c.trim())`);
  assert.deepStrictEqual((await cells("boss")).slice(0, 3), ["boss", "Lead planner", "owner"]);
  assert.deepStrictEqual((await cells("dev")).slice(0, 3), ["dev", "implementer", "implementer"]);

  // The viewed Agent's light is marked, and a click on a light opens its Agent. The old view stays until the new one's data is in (here 400 ms
  // late): no frame of the page without one of the two Agent pages, and the prompt already names the new path.
  await open("/agents/pa");
  await text("Last unpause: op,");
  assert.strictEqual(await ev(`document.querySelector(${JSON.stringify(light("pa"))}).getAttribute("aria-current")`), "page");
  assert.strictEqual(await ev(`document.querySelector(${JSON.stringify(light("ok"))}).getAttribute("aria-current")`), null);
  slowOk = 400;
  await ev(`document.querySelector(${JSON.stringify(light("ok"))}).click()`);
  let held = null, last = "";
  for (let i = 0; i < 80 && !last.includes("Last unpause: -"); i++) {
    last = await ev("document.body.innerText");
    assert(last.includes("Last unpause: op,") || last.includes("Last unpause: -"), `a blank frame: ${last}`);
    held ??= last.includes("Last unpause: op,") && last.includes("ferro:/agents/ok$");
    await sleep(25);
  }
  slowOk = 0;
  assert(held, "the old view stayed up while the new one loaded");
  assert.strictEqual(await pathname(), "/agents/ok");
  // A page that is later than 600 ms does not hold the old one longer: by about a second the new view is up (and its own data, 2 s late, is not).
  await open("/agents/pa");
  await text("Last unpause: op,");
  slowOk = 2000;
  await ev(`document.querySelector(${JSON.stringify(light("ok"))}).click()`);
  await sleep(300);
  assert((await ev("document.body.innerText")).includes("Last unpause: op,"), "still the old view at 300 ms");
  await sleep(700);
  const late = await ev("document.body.innerText");
  assert(!late.includes("Last unpause: op,") && late.includes("ferro:/agents/ok$"), `the new view by about 1 s: ${late}`);
  slowOk = 0;
  await text("Last unpause: -");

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
  for (const [command, to] of [["home", "/"], ["agents", "/agents"], ["runs", "/"], ["run 9", "/runs/9"], ["agent pa", "/agents/pa"], ["chats", "/chat"], ["chat 1", "/chat/1"]]) {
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
  for (const c of ["home", "runs", "run <id>", "agents", "agent <name>", "chats", "chat <id>", "help"]) assert((await output()).includes(c), `help lists ${c}`);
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
    await until(`location.pathname === "/" && location.search === ${JSON.stringify(query)} && document.querySelector(".runs h1")?.innerText === ${JSON.stringify(title)} && !!document.querySelector(".runs a.run, .runs p")`, `${command} to ${query} titled ${title}`);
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
  assert.deepStrictEqual(await older(), ["… older: runs --before 71", "/?before=71"]);
  await ev(`document.querySelector(".runs a.older").click()`);
  await until(`location.search === "?before=71" && document.querySelector(".runs h1")?.innerText === "Task Runs older than #71" && document.querySelector(".runs a.run")?.innerText.includes("#70")`, "the next tr");
  tr = await rows();
  assert.deepStrictEqual([tr.length, tr[0].id, tr[59].id], [60, 70, 11]);
  assert.deepStrictEqual(await older(), ["… older: runs --before 11", "/?before=11"]);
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
  assert.deepStrictEqual(await older(), [`… older: runs --repo ferro/r --before ${cursor}`, `/?repo=ferro%2Fr&before=${cursor}`]);
  await ev(`document.querySelector(".runs a.older").click()`);
  await until(`location.search === "?repo=ferro%2Fr&before=${cursor}" && document.querySelector(".runs h1")?.innerText === "Task Runs in ferro/r, older than #${cursor}" && !!document.querySelector(".runs a.run")`, "the next tr of the repo");
  tr = await rows();
  assert(tr.length > 0 && tr.every((r) => r.item.startsWith("ferro/r#") && r.id < cursor), "the same filters");
  // A reload reopens the same list from the URL alone, and a command from a filtered list unfilters it.
  await cdp("Page.navigate", { url: `${base}/?agent=dev&state=failed` });
  await until(`document.querySelector(".runs h1")?.innerText === "Task Runs by dev, in state failed" && !!document.querySelector(".runs a.run")`, "the reloaded list");
  assert.deepStrictEqual(ids(await rows()), wanted);
  assert.strictEqual(await ev(`document.querySelector(".prompt").innerText`), "ferro:/$");
  await submit("home");
  await until(`location.search === "" && document.querySelector(".runs h1")?.innerText === "Task Runs" && document.querySelectorAll(".runs a.run").length === 60`, "home from a filtered list");
  await submit("runs --agent dev");
  await until(`location.search === "?agent=dev" && document.querySelector(".runs h1")?.innerText === "Task Runs by dev"`, "a filter again");
  await submit("runs");
  await until(`location.search === "" && document.querySelector(".runs h1")?.innerText === "Task Runs" && document.querySelector(".runs a.run")?.innerText.includes("#130")`, "runs from a filtered list");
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

  // The Task Run pane (ticket command-line-ui/05). Every Run in the lights is live or not by the latest Runs; only the open one has a stream.
  paneRuns = true;
  const paneText = () => ev(`document.querySelector(".pi")?.innerText ?? ""`);
  const paneIn = (t) => until(`document.querySelector(".pi")?.innerText.includes(${JSON.stringify(t)})`, `${t} in the pane`);
  const footer = () => ev(`[...document.querySelectorAll(".pi-footer-row span")].map((s) => s.innerText)`);
  const flaring = () => ev(`Object.fromEntries([...document.querySelectorAll("a.node")].map((a) => [a.getAttribute("aria-label").split(",")[0], a.querySelector(".dot").getAnimations().length]))`);
  const background = (sel) => ev(`getComputedStyle(document.querySelector(${JSON.stringify(sel)})).backgroundColor`);
  const noDialogs = () => assert.strictEqual(dialogs.length, 2, "no browser confirm() beyond the Agent page's");
  eventRequests.length = 0;
  await open("/runs/8");
  await paneIn("Reading the code.");
  // The header: the Agent with its Role, the Run, the item in Gitea, the trigger; and `close`.
  assert.strictEqual(await ev(`document.querySelector(".pi-start span").innerText`), "dev, implementer · Task Run 8 · ferro/r#1 · issue");
  assert.strictEqual(await ev(`document.querySelector(".pi-start span a").getAttribute("href")`), "http://x/i");
  assert.strictEqual(await ev(`document.querySelector(".pi-start a.pi-close").innerText`), "close");
  // The first prompt is the task; the Agent's text is plain (no Markdown renderer yet); a tool call is a box, pending while it has no result.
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
  assert.strictEqual(await ev(`document.querySelector(".pi-asst").textContent`), "Fixed it.\nSecond line");
  assert.deepStrictEqual(await ev(`[...document.querySelectorAll(".pi-tool")].map((t) => t.className.replace("pi-tool ", ""))`), ["ok", "ok", "err", "pending"]);
  assert.strictEqual(await ev(`document.querySelector(".pi-readonly button")`), null, "no cancel on a finished Run");
  assert.strictEqual(await ev(`document.querySelector(".pi-readonly").innerText`), "Finished. A Task Run takes no messages.");
  assert((await paneText()).includes("ended completed"), "the exit reason");
  assert.strictEqual((await footer())[0].replace(/ · \S+( \S+)? · /, " · D · "), "succeeded · D · $0.0123");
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
  await until(`location.pathname === "/" && !!document.querySelector(".runs h1")`, "close to the Runs");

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
  const question = (id) => `cancel Task Run ${id}? Its processes stop and it cannot be resumed. [y/N]`;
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
  for (const [command, error] of [["run cancel 9", "run cancel: Task Run 9 is succeeded"], ["run cancel 8", "run cancel: Task Run 8 is cancelled"], ["run cancel 9999", "run cancel: no Task Run 9999"],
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
  bigTree = false;
  await cdp("Emulation.clearDeviceMetricsOverride", {});

  // The palette: base16 Deep Oceanic Next tokens on the root and an explicit background.
  assert.strictEqual(await ev(`getComputedStyle(document.documentElement).getPropertyValue("--field").trim()`), "#001c1f");
  assert.strictEqual(await ev(`getComputedStyle(document.body).backgroundColor`), "rgb(0, 28, 31)");
  console.log("question card: ok");
  proc.kill(); server.close(); process.exit(0);
});
