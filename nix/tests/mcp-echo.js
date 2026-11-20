// A stdio MCP server with one tool, `ping`: newline-delimited JSON-RPC, just enough for Pi's client (default-extensions check).
require("readline").createInterface({ input: process.stdin }).on("line", line => {
  const m = JSON.parse(line), reply = result => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id: m.id, result }) + "\n");
  if (m.method === "initialize") reply({ protocolVersion: m.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: "echo", version: "1" } });
  else if (m.method === "tools/list") reply({ tools: [{ name: "ping", description: "Answers pong.", inputSchema: { type: "object", properties: {} } }] });
  else if (m.method === "tools/call") reply({ content: [{ type: "text", text: "pong" }] });
  else if (m.id !== undefined) reply({});
});
