// Real Pi (argv: pi, then the writable copies of four bundles) loads each bundle offline and is prompted once by a mock OpenAI-compatible
// model, which records the tool names it is offered; get_commands lists the commands. The default bundle offers todo, subagent, web_fetch and
// web_search and has the built-in MCP client (`/mcp`), the lean one (three defaults excluded) offers only web_search and subagent, the
// keyless one (built with no Brave key configured) has no web_search, and a declared stdio MCP server's tool is offered.
const http = require("http"), os = require("os"), fs = require("fs"), path = require("path"), { spawn } = require("child_process"), assert = require("assert");
const [pi, def, lean, keyless, mcp] = process.argv.slice(2);
let tools;
const sse = (...chunks) => chunks.map(c => `data: ${JSON.stringify({ id: "1", object: "chat.completion.chunk", usage: { prompt_tokens: 1, completion_tokens: 1, total_tokens: 2 }, choices: [c] })}\n\n`).join("") + "data: [DONE]\n\n";
const server = http.createServer((req, res) => {
  let body = "";
  req.on("data", d => (body += d));
  req.on("end", () => {
    tools = JSON.parse(body).tools.map(t => t.function.name);
    res.writeHead(200, { "content-type": "text/event-stream" });
    res.end(sse({ index: 0, delta: { role: "assistant", content: "ok" } }, { index: 0, delta: {}, finish_reason: "stop" }));
  });
});
const home = fs.mkdtempSync(path.join(os.tmpdir(), "defext-"));
const run = dir => new Promise((resolve, reject) => {
  const p = spawn(pi, ["--mode", "rpc", "--no-session"], { cwd: home, env: { ...process.env, HOME: home, PI_CODING_AGENT_DIR: dir, PI_OFFLINE: "1", PI_TELEMETRY: "0", PI_SKIP_VERSION_CHECK: "1" } });
  const records = [], timer = setTimeout(() => reject(new Error("timeout: " + JSON.stringify(records))), 60000);
  let buf = "", err = "";
  p.stderr.on("data", d => (err += d));
  p.stdout.on("data", d => {
    buf += d;
    for (let i; (i = buf.indexOf("\n")) >= 0; buf = buf.slice(i + 1)) {
      const r = JSON.parse(buf.slice(0, i));
      records.push(r);
      if (r.type === "agent_settled") { clearTimeout(timer); p.stdin.end(); p.on("exit", () => resolve({ commands: records.find(x => x.command === "get_commands").data.commands, tools: tools.slice().sort(), err })); }
    }
  });
  p.stdin.write(JSON.stringify({ type: "get_commands" }) + "\n" + JSON.stringify({ type: "prompt", message: "hi" }) + "\n");
});
const names = ({ commands }) => commands.map(c => c.name).sort();
const builtin = ({ commands }, n) => commands.some(c => c.name === n && c.sourceInfo.source.startsWith("builtin"));

server.listen(0, "127.0.0.1", async () => {
  // The mock stands in for the provider in every bundle, as the settings and models a Run would have.
  for (const dir of [def, lean, keyless, mcp]) {
    const s = JSON.parse(fs.readFileSync(path.join(dir, "settings.json")));
    fs.writeFileSync(path.join(dir, "settings.json"), JSON.stringify({ ...s, defaultProvider: "mock", defaultModel: "m" }));
    fs.writeFileSync(path.join(dir, "models.json"), JSON.stringify({ providers: { mock: { baseUrl: `http://127.0.0.1:${server.address().port}/v1`, api: "openai-completions", apiKey: "x", models: [{ id: "m", reasoning: false }] } } }));
  }
  const base = ["read", "bash", "edit", "write"];
  let r = await run(def);
  assert.deepStrictEqual(r.tools, [...base, "subagent", "todo", "web_fetch", "web_search"].sort(), r);
  assert(builtin(r, "mcp") && names(r).includes("todos"), names(r)); // MCP is present with no servers, so it offers no tool of its own
  r = await run(lean);
  assert.deepStrictEqual(r.tools, [...base, "subagent", "web_search"].sort(), r);
  assert(!builtin(r, "mcp") && !names(r).includes("todos"), names(r));
  r = await run(keyless);
  assert.deepStrictEqual(r.tools, [...base, "subagent", "todo", "web_fetch"].sort(), r);
  r = await run(mcp);
  assert(r.tools.includes("mcp__echo__ping") && builtin(r, "mcp"), r);
  console.log("default extensions: ok");
  server.close();
});
