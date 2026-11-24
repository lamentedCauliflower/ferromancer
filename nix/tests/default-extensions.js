// Real Pi (argv: pi, then the writable copies of four bundles) loads each bundle offline and is prompted once by a mock OpenAI-compatible
// model, which records the tool names it is offered; get_commands lists the commands. The default bundle, with sub-agents on, offers todo, subagent,
// web_fetch and web_search and has the built-in MCP client (`/mcp`); the lean one (three defaults excluded, sub-agents off) offers only web_search, the
// keyless one (built with no Brave key configured, sub-agents off) has no web_search or subagent, and a declared stdio MCP server's tool is offered.
// Then the default bundle delegates to a sub-agent that delegates again, each answering through the same mock: the `subagent` tool_execution_end
// carries every child's usage in its details (ticket 95, even when the call asks for `background`, which the patched package ignores), and the
// record is written to argv's last path as the sample the backend's tests read (tests/fixtures/subagent-tool-execution-end.json).
const http = require("http"), os = require("os"), fs = require("fs"), path = require("path"), { spawn } = require("child_process"), assert = require("assert");
const [pi, def, lean, keyless, mcp, sample] = process.argv.slice(2);
let tools;
const sse = (...chunks) => chunks.map(c => `data: ${JSON.stringify({ id: "1", object: "chat.completion.chunk", usage: { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 }, choices: [c] })}\n\n`).join("") + "data: [DONE]\n\n";
const server = http.createServer((req, res) => {
  let body = "";
  req.on("data", d => (body += d));
  req.on("end", () => {
    const { tools: t, messages } = JSON.parse(body), last = messages[messages.length - 1];
    tools = t.map(x => x.function.name);
    const text = typeof last.content === "string" ? last.content : (last.content || []).map(c => c.text).join("");
    const call = args => ({ index: 0, delta: { role: "assistant", tool_calls: [{ index: 0, id: "call_1", type: "function", function: { name: "subagent", arguments: JSON.stringify(args) } }] } });
    // The parent is told to delegate, its child to delegate again; every request after a tool result, and the grandchild's, is answered.
    const reply = last.role === "tool" ? null : text === "delegate" ? call({ task: "child", background: true }) : text === "Task: child" ? call({ task: "grandchild" }) : null;
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(reply ? sse(reply, { index: 0, delta: {}, finish_reason: "tool_calls" }) : sse({ index: 0, delta: { role: "assistant", content: "ok" } }, { index: 0, delta: {}, finish_reason: "stop" }));
  });
});
const home = fs.mkdtempSync(path.join(os.tmpdir(), "defext-"));
const run = (dir, message = "hi") => new Promise((resolve, reject) => {
  const p = spawn(pi, ["--mode", "rpc", "--no-session"], { cwd: home, env: { ...process.env, HOME: home, PI_CODING_AGENT_DIR: dir, PI_OFFLINE: "1", PI_TELEMETRY: "0", PI_SKIP_VERSION_CHECK: "1" } });
  const records = [], timer = setTimeout(() => reject(new Error("timeout: " + JSON.stringify(records))), 60000);
  let buf = "", err = "";
  p.stderr.on("data", d => (err += d));
  p.stdout.on("data", d => {
    buf += d;
    for (let i; (i = buf.indexOf("\n")) >= 0; buf = buf.slice(i + 1)) {
      const r = JSON.parse(buf.slice(0, i));
      records.push(r);
      if (r.type === "agent_settled") { clearTimeout(timer); p.stdin.end(); p.on("exit", () => resolve({ commands: records.find(x => x.command === "get_commands").data.commands, tools: tools.slice().sort(), err, records })); }
    }
  });
  p.stdin.write(JSON.stringify({ type: "get_commands" }) + "\n" + JSON.stringify({ type: "prompt", message }) + "\n");
});
const names = ({ commands }) => commands.map(c => c.name).sort();
const builtin = ({ commands }, n) => commands.some(c => c.name === n && c.sourceInfo.source.startsWith("builtin"));

server.listen(0, "127.0.0.1", async () => {
  // The mock stands in for the provider in every bundle, as the settings and models a Run would have.
  for (const dir of [def, lean, keyless, mcp]) {
    const s = JSON.parse(fs.readFileSync(path.join(dir, "settings.json")));
    fs.writeFileSync(path.join(dir, "settings.json"), JSON.stringify({ ...s, defaultProvider: "mock", defaultModel: "m" }));
    fs.writeFileSync(path.join(dir, "models.json"), JSON.stringify({ providers: { mock: { baseUrl: `http://127.0.0.1:${server.address().port}/v1`, api: "openai-completions", apiKey: "x", models: [{ id: "m", reasoning: false, cost: { input: 500, output: 1000, cacheRead: 0, cacheWrite: 0 } }] } } }));
  }
  const base = ["read", "bash", "edit", "write"];
  let r = await run(def);
  assert.deepStrictEqual(r.tools, [...base, "subagent", "todo", "web_fetch", "web_search"].sort(), r);
  assert(builtin(r, "mcp") && names(r).includes("todos"), names(r)); // MCP is present with no servers, so it offers no tool of its own
  r = await run(lean);
  assert.deepStrictEqual(r.tools, [...base, "web_search"].sort(), r);
  assert(!builtin(r, "mcp") && !names(r).includes("todos"), names(r));
  r = await run(keyless);
  assert.deepStrictEqual(r.tools, [...base, "todo", "web_fetch"].sort(), r);
  r = await run(mcp);
  assert(r.tools.includes("mcp__echo__ping") && builtin(r, "mcp"), r);
  // Three assistant messages below the parent: the grandchild's one, the child's tool call and its answer, each 15 tokens and 0.01 USD.
  r = await run(def, "delegate");
  const end = r.records.find(x => x.type === "tool_execution_end" && x.toolName === "subagent");
  assert(end && !end.isError, r.records);
  const usages = d => d.results.flatMap(x => x.messages).flatMap(m => (m.role === "assistant" ? [m.usage] : m.toolName === "subagent" ? usages(m.details) : []));
  const all = usages(end.result.details);
  assert.deepStrictEqual([all.length, all.reduce((n, u) => n + u.totalTokens, 0)], [3, 45], all);
  assert(Math.abs(all.reduce((n, u) => n + u.cost.total, 0) - 0.03) < 1e-9, all);
  // The only edit: the system messages (Pi's prompt, with store paths in it) are emptied.
  const slim = (k, v) => (k === "messages" ? v.map(m => (m.role === "system" ? { role: "system", content: "", timestamp: m.timestamp } : m)) : v);
  fs.writeFileSync(sample, JSON.stringify(end, slim) + "\n");
  console.log("default extensions: ok");
  server.close();
});
