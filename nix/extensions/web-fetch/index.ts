// web_fetch (ticket 18): GET one http(s) URL and return it as text. Every maintained Pi fetch package needs an HTML-to-Markdown
// library, which Pi packages cannot carry here (nix/bundle.nix refuses runtime `dependencies`), so this is Node's own fetch plus a
// crude tag stripper. ponytail: regex HTML-to-text, no readability pass and no JavaScript, so a client-rendered page comes back empty;
// swap in a pinned package once bundles can carry node_modules. No npm dependencies. The Run's own firewall decides what it can reach.
const MAX_BYTES = 2_000_000, MAX_CHARS = 50_000, TIMEOUT_MS = 30_000;

const entities: Record<string, string> = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " " };
const decode = (s: string) =>
  s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (m, e: string) =>
    e[0] === "#" ? String.fromCodePoint(e[1].toLowerCase() === "x" ? parseInt(e.slice(2), 16) : +e.slice(1)) : entities[e.toLowerCase()] ?? m);

function htmlToText(html: string): string {
  const title = /<title[^>]*>([\s\S]*?)<\/title>/i.exec(html)?.[1];
  const body = html
    .replace(/<(script|style|noscript|svg|head)\b[\s\S]*?<\/\1>|<!--[\s\S]*?-->/gi, "")
    .replace(/<a\b[^>]*?href=["']([^"']+)["'][^>]*>([\s\S]*?)<\/a>/gi, "$2 ($1)")
    .replace(/<\/?(p|div|br|li|ul|ol|h[1-6]|tr|table|section|article|header|footer|pre|blockquote)\b[^>]*>/gi, "\n")
    .replace(/<[^>]+>/g, "");
  const text = decode(body).replace(/[ \t\f\v]+/g, " ").replace(/ *\n */g, "\n").replace(/\n{3,}/g, "\n\n").trim();
  return (title ? `# ${decode(title).trim()}\n\n` : "") + text;
}

export default function (pi: any) {
  pi.registerTool({
    name: "web_fetch",
    label: "Fetch a web page",
    description: "Fetch one http or https URL with a GET and return its content as plain text (HTML is reduced to text with links as `text (url)`). Pages that need JavaScript to render come back empty. Output is cut at 50000 characters.",
    parameters: { type: "object", properties: { url: { type: "string", description: "The absolute http or https URL." } }, required: ["url"] },
    async execute(_id: string, p: any, signal?: AbortSignal) {
      const url = new URL(p.url);
      if (url.protocol !== "http:" && url.protocol !== "https:") throw new Error("Only http and https URLs can be fetched.");
      const res = await fetch(url, {
        headers: { "user-agent": "ferromancer-pi-web-fetch", accept: "text/html,text/*,application/json;q=0.9,*/*;q=0.1" },
        signal: AbortSignal.any([...(signal ? [signal] : []), AbortSignal.timeout(TIMEOUT_MS)]),
      });
      if (!res.ok) throw new Error(`${url} answered ${res.status} ${res.statusText}`);
      const type = res.headers.get("content-type") ?? "";
      if (!/^text\/|json|xml|javascript/i.test(type)) throw new Error(`${url} is ${type || "of unknown type"}, not text.`);
      // Read at most MAX_BYTES, then stop the download.
      const chunks: Uint8Array[] = [];
      let size = 0;
      for await (const c of res.body as any) {
        chunks.push(c);
        if ((size += c.length) >= MAX_BYTES) break;
      }
      const raw = Buffer.concat(chunks).toString("utf8");
      let text = /html/i.test(type) ? htmlToText(raw) : raw;
      if (text.length > MAX_CHARS) text = text.slice(0, MAX_CHARS) + `\n\n[cut at ${MAX_CHARS} characters]`;
      return { content: [{ type: "text", text: text || "(the page has no text)" }], details: {} };
    },
  });
}
