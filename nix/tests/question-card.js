// The built SPA in headless Chromium (argv: chromium, the built web assets) against a mock API. The chat page: after a "reload" the Run
// is found from the pending question and its stream replays the questions, and each kind of card is answered through the page itself.
// The Run page (ticket 42): a live Run has a Cancel button that asks first (declining posts nothing, confirming POSTs to the Run's cancel URL
// and the page then shows the state the API now reports); a finished Run has no button.
// The Agent page (ticket 44): an unpaused Agent has no Unpause button; a paused one has it, declining the confirmation posts nothing, and confirming POSTs to
// the Agent's unpause URL and the page then shows it unpaused, with the last unpause (who, when).
// The header's Escalation count (ticket 45): the figures render and each links to its assigned-to-me view in Gitea.
// The Conversation list and history (ticket 54): every Conversation, newest first with its title, and opening one shows its session's messages
// and tool calls rendered as the live chat renders them.
// The Chat Memory editor (ticket 58): the Agent page loads a chatable Agent's memory with its byte counter and when and in which Conversation it last
// changed, a save PUTs the whole text and the last change then names the Operator, and over the cap the counter says so and Save sends nothing.
// A `memory` tool call in a Conversation shows as a Chat Memory event of its own, not as an ordinary tool call.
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
const cancels = []; // every POST to a Run's cancel URL
let run8 = "running"; // the mock Run 8's state, which the cancel POST changes
const detail = (id, state) => ({ id, agent: "dev", state, trigger: "issue", repo: "ferro/r", issue: 1, started_at: "2026-01-01T00:00:00Z", ended_at: state === "running" ? null : "2026-01-01T00:01:00Z", exit_reason: null, item_url: "http://x/i", tokens: null, cost: null, transcript: [], transcript_expired: false, retention_days: 30 });
const unpauses = []; // every POST to an Agent's unpause URL
let paused = true; // the mock Agent "pa"'s pause, which the unpause POST lifts
const agent = (name, p, last) => ({ name, role: "implementer", description: "d", reports_to: null, model: "m", chatable: false, healthy: true, reason: null, paused: p, paused_until: p ? "2099-01-01T00:00:00Z" : null, limits: { daily_cost_cap: 1, run_timeout: 60, max_concurrent_runs: null }, spent_today: 2, cap_spent: last ? 0 : 2, last_unpause: last, runs: [] });
const expired = { ...detail(10, "succeeded"), transcript: null, transcript_expired: true, retention_days: 45 };
const server = http.createServer((req, res) => {
  let body = "";
  req.on("data", d => (body += d));
  req.on("end", () => {
    const [, , , , , qid] = req.url.split("/");
    if (req.url === "/api/conversations") return res.end(JSON.stringify(conversations));
    if (req.url === "/api/conversations/1") return res.end(JSON.stringify({ ...conversations[0], run: 7, history }));
    if (req.url === "/api/agents") return res.end(JSON.stringify([{ ...agent("dev", false, null), chatable: true }]));
    if (req.url === "/api/escalations") return res.end(JSON.stringify({ issues: 2, pulls: 1 }));
    if (req.url === "/api/runs/7/events") {
      res.writeHead(200, { "content-type": "text/event-stream" });
      return items.forEach((item, index) => res.write(`event: item\nid: ${index + 1}\ndata: ${JSON.stringify({ index, item })}\n\n`)); // left open, like a live Run
    }
    if (req.url === "/api/runs/10") return res.end(JSON.stringify(expired));
    if (req.url === "/api/runs/9") return res.end(JSON.stringify(detail(9, "succeeded")));
    if (req.url === "/api/runs/8") return res.end(JSON.stringify(detail(8, run8)));
    if (req.url === "/api/runs/8/events") return res.writeHead(200, { "content-type": "text/event-stream" }).write(": live\n\n"); // left open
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
    if (req.method === "POST" && req.url === "/api/runs/8/cancel") {
      cancels.push(req.url);
      run8 = "cancelled";
      return res.end(JSON.stringify({ state: run8 }));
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

  // A finished Run has no Cancel button.
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/runs/9` });
  await text("succeeded");
  assert.strictEqual(await ev(`[...document.querySelectorAll("button")].some(b => b.textContent === "Cancel Run")`), false);
  // An expired transcript (ticket 36) is a notice with the retention period, not an error; the metadata is still shown.
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/runs/10` });
  await text("Transcript expired after 45 days");
  assert((await ev("document.body.innerText")).includes("Agent: dev") && !/Could not load/.test(await ev("document.body.innerText")));
  // A live one has it. Declining the confirmation posts nothing; confirming POSTs to its cancel URL, and the page shows the new state with no button.
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/runs/8` });
  const cancel = `[...document.querySelectorAll("button")].find(b => b.textContent === "Cancel Run")`;
  await until(`!!(${cancel})`, "Cancel Run");
  await ev(`${cancel}.click()`);
  assert.strictEqual(dialogs.length, 1);
  assert.deepStrictEqual(cancels, [], "declined: nothing posted");
  accept = true;
  await ev(`${cancel}.click()`);
  await text("cancelled");
  await until(`!(${cancel})`, "the button gone");
  assert.strictEqual(dialogs.length, 2);
  assert.deepStrictEqual(cancels, ["/api/runs/8/cancel"]);
  // The Agent page: no button unless paused; declining posts nothing; confirming POSTs and the page shows it unpaused with who unpaused it.
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/agents/ok` });
  await text("Last unpause: -");
  assert.strictEqual(await ev(`[...document.querySelectorAll("button")].some(b => b.textContent === "Unpause")`), false);
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/agents/pa` });
  const unpause = `[...document.querySelectorAll("button")].find(b => b.textContent === "Unpause")`;
  await until(`!!(${unpause})`, "Unpause");
  accept = false;
  await ev(`${unpause}.click()`);
  assert.strictEqual(dialogs.length, 3);
  assert.deepStrictEqual(unpauses, [], "declined: nothing posted");
  accept = true;
  await ev(`${unpause}.click()`);
  await text("Last unpause: op,");
  await until(`!(${unpause})`, "the button gone");
  assert.strictEqual(dialogs.length, 4);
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
  console.log("question card: ok");
  proc.kill(); server.close(); process.exit(0);
});
