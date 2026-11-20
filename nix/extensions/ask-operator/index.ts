// ask_operator (ticket 55): the Chat Run's way to ask the Operator a question and wait for the answer. Pi turns each
// ctx.ui dialog into an `extension_ui_request` on its RPC stdout and blocks until the host sends the matching
// `extension_ui_response` (docs/rpc-extension-ui.md), which the Ferromancer backend relays to the API. No npm
// dependencies: Pi validates `parameters` as plain JSON Schema, and the types come from Pi at load time.
// Only Chat Runs load it (ferro-run adds it with `-e`), so a Task Run has no such tool.
export default function (pi: any) {
  pi.registerTool({
    name: "ask_operator",
    label: "Ask the Operator",
    description:
      "Ask the Operator (the human who owns this Ferro) one question and wait for the answer. " +
      "kind `choice`: pick one of `options`. kind `text`: a free-text answer. kind `confirm`: yes or no.",
    promptGuidelines: ["Use ask_operator for one question at a time when you need a decision or a fact only the Operator has."],
    parameters: {
      type: "object",
      properties: {
        question: { type: "string", description: "The question, as the Operator reads it." },
        kind: { type: "string", enum: ["choice", "text", "confirm"] },
        options: { type: "array", items: { type: "string" }, description: "The choices; required for kind `choice`." },
      },
      required: ["question", "kind"],
    },
    async execute(_id: string, p: any, signal: AbortSignal | undefined, _update: unknown, ctx: any) {
      const text = (t: string) => ({ content: [{ type: "text", text: t }], details: {} });
      if (p.kind === "choice" && !p.options?.length) return text("Error: kind `choice` needs `options`.");
      // The signal ends the dialog when the Run is aborted (the Operator never answered). No timeout of our own: the Run's idle timeout is the limit.
      const o = { signal };
      const answer =
        p.kind === "choice" ? await ctx.ui.select(p.question, p.options, o)
        : p.kind === "confirm" ? await ctx.ui.confirm(p.question, "", o)
        : await ctx.ui.input(p.question, undefined, o);
      // undefined is a dismissed dialog; a dismissed confirm cannot be told from a no.
      if (answer === undefined) return text("The Operator did not answer.");
      return text(p.kind === "confirm" ? (answer ? "yes" : "no") : String(answer));
    },
  });
}
