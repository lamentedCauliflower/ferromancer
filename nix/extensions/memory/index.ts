// memory (ticket 57): the Chat Run's way to replace its Chat Memory, the notes that every later Conversation of this Agent
// starts with. The extension cannot write the file (it lives on the state volume, the backend's alone), so it raises an
// `editor` dialog titled `ferro:memory` whose prefill is the new content: in RPC mode Pi puts it on stdout as an
// `extension_ui_request` and blocks until the backend, which validates and saves it, answers with an `extension_ui_response`
// (docs/rpc-extension-ui.md). The answer's value is `ok`, or the reason the memory was not saved. No npm dependencies.
// Only Chat Runs load it (ferro-run adds it with `-e`), so a Task Run has no such tool.
export default function (pi: any) {
  pi.registerTool({
    name: "memory",
    label: "Chat Memory",
    description:
      "Replace your Chat Memory: notes that are shown to you at the start of every Conversation with the Operator. " +
      "`content` is the whole new memory (Markdown), not an addition, so include what you want to keep. " +
      "Limited to about 16 KB (16384 bytes); a longer one is rejected and nothing is saved.",
    promptGuidelines: ["Use memory to keep the Operator's preferences and context across Conversations; keep it short and current."],
    parameters: {
      type: "object",
      properties: { content: { type: "string", description: "The whole new Chat Memory." } },
      required: ["content"],
    },
    async execute(_id: string, p: any, _signal: unknown, _update: unknown, ctx: any) {
      const answer = await ctx.ui.editor("ferro:memory", p.content);
      if (answer !== "ok") throw new Error(answer ?? "The memory was not saved.");
      return { content: [{ type: "text", text: "Memory saved." }], details: {} };
    },
  });
}
