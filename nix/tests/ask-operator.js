// Real Pi (argv: pi, ask_operator's extension, memory's extension) in RPC mode, offline, against a mock OpenAI-compatible model that
// calls ask_operator (or memory) once, then answers with what the tool returned. The client answers each extension UI request the way the backend does.
const http = require("http"), os = require("os"), fs = require("fs"), path = require("path"), { spawn } = require("child_process"), assert = require("assert");
const [pi, ext, memExt] = process.argv.slice(2);
let call, tools, tool = "ask_operator"; // the arguments of the tool call the model makes next; the tool names of its latest request
const sse = (...chunks) => chunks.map(c => `data: ${JSON.stringify({ id: "1", object: "chat.completion.chunk", usage: { prompt_tokens: 1, completion_tokens: 1, total_tokens: 2 }, choices: [c] })}\n\n`).join("") + "data: [DONE]\n\n";
const server = http.createServer((req, res) => {
  let body = "";
  req.on("data", d => (body += d));
  req.on("end", () => {
    const j = JSON.parse(body), last = j.messages.at(-1);
    tools = j.tools.map(t => t.function.name);
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(last.role === "tool"
      ? sse({ index: 0, delta: { role: "assistant", content: "got: " + last.content } }, { index: 0, delta: {}, finish_reason: "stop" })
      : sse({ index: 0, delta: { role: "assistant", tool_calls: [{ index: 0, id: "c1", type: "function", function: { name: tool, arguments: JSON.stringify(call) } }] } }, { index: 0, delta: {}, finish_reason: "tool_calls" }));
  });
});

const home = fs.mkdtempSync(path.join(os.tmpdir(), "ask-"));
const run = (extra, c, respond) => new Promise((resolve, reject) => {
  call = c;
  const p = spawn(pi, ["--mode", "rpc", "--no-session", ...extra], { env: { ...process.env, HOME: home, PI_CODING_AGENT_DIR: path.join(home, "agent"), PI_OFFLINE: "1", PI_TELEMETRY: "0", PI_SKIP_VERSION_CHECK: "1" } });
  const records = [], timer = setTimeout(() => reject(new Error("timeout: " + JSON.stringify(records))), 60000);
  let buf = "";
  p.stdout.on("data", d => {
    buf += d;
    for (let i; (i = buf.indexOf("\n")) >= 0; buf = buf.slice(i + 1)) {
      const r = JSON.parse(buf.slice(0, i));
      records.push(r);
      if (r.type === "extension_ui_request") p.stdin.write(JSON.stringify(respond(r)) + "\n");
      if (r.type === "agent_settled") { clearTimeout(timer); p.stdin.end(); p.on("exit", code => resolve({ records, code })); }
    }
  });
  p.stdin.write(JSON.stringify({ type: "prompt", message: "hi" }) + "\n");
});
const result = ({ records }) => records.find(r => r.type === "tool_execution_end")?.result.content[0].text;
const ui = ({ records }) => records.find(r => r.type === "extension_ui_request");

server.listen(0, "127.0.0.1", async () => {
  fs.mkdirSync(path.join(home, "agent"));
  fs.writeFileSync(path.join(home, "agent/models.json"), JSON.stringify({ providers: { mock: { baseUrl: `http://127.0.0.1:${server.address().port}/v1`, api: "openai-completions", apiKey: "x", models: [{ id: "m", reasoning: false }] } } }));
  fs.writeFileSync(path.join(home, "agent/settings.json"), JSON.stringify({ defaultProvider: "mock", defaultModel: "m", defaultProjectTrust: "never" }));
  const answer = a => r => ({ type: "extension_ui_response", id: r.id, ...a });
  let r = await run(["-e", ext], { question: "Which?", kind: "choice", options: ["a", "b"] }, answer({ value: "b" }));
  assert(tools.includes("ask_operator"), tools);
  assert.deepStrictEqual({ ...ui(r), id: 0 }, { type: "extension_ui_request", id: 0, method: "select", title: "Which?", options: ["a", "b"] });
  assert.strictEqual(result(r), "b");
  r = await run(["-e", ext], { question: "Sure?", kind: "confirm" }, answer({ confirmed: true }));
  assert.strictEqual(ui(r).method, "confirm"); assert.strictEqual(result(r), "yes");
  r = await run(["-e", ext], { question: "Name?", kind: "text" }, answer({ cancelled: true }));
  assert.strictEqual(ui(r).method, "input"); assert.strictEqual(result(r), "The Operator did not answer.");
  // An abort (the Run's idle timeout, unanswered) ends the dialog, the tool returns and Pi settles as aborted, exiting 0 when stdin closes.
  r = await run(["-e", ext], { question: "Which?", kind: "choice", options: ["a"] }, () => ({ type: "abort" }));
  assert.strictEqual(result(r), "The Operator did not answer."); assert.strictEqual(r.code, 0);
  assert(r.records.some(x => x.type === "agent_settled" && x.aborted));
  // Without -e (a Task Run) the model is not offered the tool.
  await run([], {}, () => assert.fail("no UI request without the extension"));
  assert(!tools.includes("ask_operator"), tools);
  // memory: the update is an `editor` request titled ferro:memory with the content as its prefill; `ok` is a saved memory, any other answer a tool error
  // carrying it, and a dismissal an error too. Without -e there is no such tool.
  tool = "memory";
  r = await run(["-e", memExt], { content: "likes tabs" }, answer({ value: "ok" }));
  assert(tools.includes("memory"), tools);
  assert.deepStrictEqual({ ...ui(r), id: 0 }, { type: "extension_ui_request", id: 0, method: "editor", title: "ferro:memory", prefill: "likes tabs" });
  assert.strictEqual(result(r), "Memory saved."); assert(!r.records.find(x => x.type === "tool_execution_end").isError);
  r = await run(["-e", memExt], { content: "too long" }, answer({ value: "Chat Memory is limited to 16384 bytes" }));
  assert.strictEqual(result(r), "Chat Memory is limited to 16384 bytes"); assert(r.records.find(x => x.type === "tool_execution_end").isError);
  r = await run(["-e", memExt], { content: "x" }, answer({ cancelled: true }));
  assert.strictEqual(result(r), "The memory was not saved."); assert(r.records.find(x => x.type === "tool_execution_end").isError);
  await run([], {}, () => assert.fail("no UI request without the extension"));
  assert(!tools.includes("memory"), tools);
  console.log("ask_operator, memory: ok");
  server.close();
});
