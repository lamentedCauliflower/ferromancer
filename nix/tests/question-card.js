// The built SPA in headless Chromium (argv: chromium, the built web assets) against a mock API. The chat page: after a "reload" the Run
// is found from the pending question and its stream replays the questions, and each kind of card is answered through the page itself.
// The Run page (ticket 42): a live Run has a Cancel button that asks first (declining posts nothing, confirming POSTs to the Run's cancel URL
// and the page then shows the state the API now reports); a finished Run has no button.
// The Agent page (ticket 44): an unpaused Agent has no Unpause button; a paused one has it, declining the confirmation posts nothing, and confirming POSTs to
// the Agent's unpause URL and the page then shows it unpaused, with the last unpause (who, when).
// The header's Escalation count (ticket 45): the figures render and each links to its assigned-to-me view in Gitea.
const http = require("http"), fs = require("fs"), os = require("os"), path = require("path"), assert = require("assert"), { spawn } = require("child_process");
const [chromium, dist] = process.argv.slice(2);
const q = (id, kind, title, options = [], answer = null) => ({ type: "question", id, kind, title, options, answer });
const items = [
  q("q1", "choice", "Which colour?", ["red", "blue"]), q("q2", "confirm", "Sure?"), q("q3", "text", "Your name?"),
  q("q4", "confirm", "Already done?", [], { confirmed: false }), q("q5", "choice", "Skip this?", ["a"]),
];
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
    if (req.url === "/api/conversations/1/questions") return res.end(JSON.stringify([{ run: 7, ...items[0], answer: undefined }]));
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
  await cdp("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/chat/1` });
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
  console.log("question card: ok");
  proc.kill(); server.close(); process.exit(0);
});
