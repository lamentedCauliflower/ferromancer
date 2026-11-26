// The Pi-style pane (ported from the prototype's PiChat): the transcript like Pi's terminal, a tool call a box shaded by how it went, the footer. A Conversation
// has a composer and takes `ask_operator` questions; a Task Run is read only. Both draw the same `Item`, with the Agent's Markdown rendered by react-markdown: raw HTML in
// it is shown as text, never made an element, and nothing here sets innerHTML.
import { useEffect, useRef, useState } from "react";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { ask } from "./confirm.js";
import { cached, click, close, failure, loading, post, prefetch, redirect, refresh, usd, useDraft, useJSON, useStream } from "./data.js";
import { cancelConfirm, live } from "./line.js";
import { duration } from "./runs.jsx";

const PREVIEW = 5; // Pi's BASH_PREVIEW_LINES

// A tool call: the last 5 lines of its output, all of them once clicked.
function Tool({ it }) {
  const [open, setOpen] = useState(false);
  const lines = it.result == null ? [] : it.result.replace(/\n+$/, "").split("\n");
  const hidden = open ? 0 : Math.max(0, lines.length - PREVIEW);
  const title = it.name === "bash" ? `$ ${it.args?.command ?? "..."}` : `${it.name} ${it.args ? JSON.stringify(it.args, (_, v) => (v === null ? undefined : v)) : ""}`;
  return (
    <div className={`pi-tool ${it.result == null ? "pending" : it.is_error ? "err" : "ok"}`} onClick={() => (hidden || open ? setOpen(!open) : null)}>
      <div className="pi-tool-title">{title}</div>
      {lines.length > 0 && (
        <div className="pi-out">
          {hidden > 0 && <div className="pi-muted">... ({hidden} earlier lines, click to expand)</div>}
          {lines.slice(hidden).join("\n")}
        </div>
      )}
    </div>
  );
}

// ask_operator, drawn as Pi's selector: the chosen line marked with →. ↑/↓ and Enter, or a click, answer; the last option, Cancel, tells the Agent there is no answer
// (for good); Esc only leaves the question open and goes to the composer. A text question takes a typed answer, and its Cancel is a click. The answer is Pi's own
// response fields (`value`, `confirmed` or `cancelled`), shown once answered, whether the stream says so or our POST did. A 409 means someone else answered first or the
// Run is over: the stream then carries the answer, if there is one. It takes the focus when it appears, unless the Operator is typing, and gives it back to the composer.
function Ask({ q, conv }) {
  const [sel, setSel] = useState(0);
  const [typed, setTyped] = useState("");
  const [sent, setSent] = useState(null);
  const [taken, setTaken] = useState(false);
  const [error, setError] = useState(null);
  const box = useRef();
  useEffect(() => { // not while the Operator is typing: the focus is on the body, or on a field with nothing in it
    const f = document.activeElement;
    if (f === document.body || !f.value) (box.current?.querySelector("input") ?? box.current)?.focus({ preventScroll: true });
  }, []);
  const opts = q.kind === "choice" ? q.options : q.kind === "confirm" ? ["Yes", "No"] : [];
  const rows = [...opts, "Cancel"];
  const answer = (body) =>
    post(`/api/conversations/${conv}/questions/${encodeURIComponent(q.id)}/answer`, body)
      .then((r) => (r.status === 204 ? (setSent(body), document.querySelector(".pi textarea")?.focus()) : r.status === 409 ? setTaken(true) : failure(r)))
      .catch((e) => setError(e.message));
  const pick = (i) => answer(i === opts.length ? { cancelled: true } : q.kind === "confirm" ? { confirmed: i === 0 } : { value: opts[i] });
  const given = q.answer ?? sent;
  if (given) return <div className="pi-custom"><span className="pi-label">asked</span> {q.title} <span className="pi-muted">→</span> {given.value ?? (given.cancelled ? "cancelled" : given.confirmed ? "Yes" : "No")}</div>;
  const key = (e) => {
    if (taken) return;
    if (e.key === "ArrowDown") (e.preventDefault(), setSel((s) => Math.min(s + 1, opts.length)));
    else if (e.key === "ArrowUp") (e.preventDefault(), setSel((s) => Math.max(s - 1, 0)));
    else if (e.key === "Enter" && opts.length) (e.preventDefault(), pick(sel));
    else if (e.key === "Escape") document.querySelector(".pi textarea")?.focus();
  };
  return (
    <div className="pi-ask" role="group" aria-label={q.title} tabIndex={0} ref={box} onKeyDown={key}>
      <div className="pi-ask-title">{q.title}</div>
      {rows.map((o, i) => <div key={i} className={opts.length && i === sel ? "pi-opt on" : "pi-opt"} onMouseEnter={() => setSel(i)} onClick={() => !taken && pick(i)}>{opts.length && i === sel ? "→ " : "  "}{o}</div>)}
      {q.kind === "text" && <input className="pi-ask-input" aria-label={q.title} value={typed} placeholder="type the answer, Enter" onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => e.key === "Enter" && typed && !taken && answer({ value: typed })} />}
      {taken && <div className="pi-muted">Already answered</div>}
      {error && <div className="pi-muted">Could not answer: {error}</div>}
      <div className="pi-ask-hint">{opts.length ? "↑ ↓ and Enter, or click" : "type the answer and Enter"} · Esc leaves it open</div>
    </div>
  );
}

// An image in Agent Markdown is never loaded (its URL would be fetched, with whatever the Agent put in it, as the page draws): its alt text, as a link to open if wanted.
const Picture = ({ src, alt }) => <a href={src}>{alt || src}</a>;

// One entry of a transcript. `task`: the first prompt of a Task Run, which is the task. `conv`: the Conversation, whose questions these are.
export function Item({ it, task, conv }) {
  if (it.type === "message") {
    if (task && it.role === "user") return <div className="pi-custom"><span className="pi-label">the task</span> {it.text}</div>;
    return it.role === "user" ? <div className="pi-user">{it.text}</div> : <div className="pi-asst"><Markdown remarkPlugins={[remarkGfm]} components={{ img: Picture }}>{it.text}</Markdown></div>;
  }
  if (it.type === "question") return <Ask q={it} conv={conv} />;
  // A Chat Memory change is an event of its own, not one more tool call: the memory becomes part of every later Chat Run's prompt, so it must be seen.
  // ponytail: the outcome, not the new memory itself, which the Agent's note shows in full.
  if (it.name === "ask_operator" && it.result == null) return null; // while open its question is drawn as its own item, the selector; answered, the box keeps the answer
  if (it.name === "memory") return <div className="pi-custom pi-memory"><span className="pi-label">{it.is_error ? "Chat Memory not saved" : "Chat Memory updated"}</span> {it.result ?? "..."}</div>;
  return <Tool it={it} />;
}

const Footer = ({ left, model }) => <div className="pi-footer"><div className="pi-footer-row"><span>{left}</span><span>{model}</span></div></div>;
// What a pane says for an id the API does not know.
const Gone = ({ what, see }) => <section className="pi"><div className="pi-log"><div className="pi-start"><span>No {what} in this Ferro. <a href={see[0]} onClick={click(see[0])}>See {see[1]}</a>.</span></div></div></section>;

// A Task Run, read only: it works from its issue or pull request, so where a Conversation has its editor this says so, and the footer sits in the same place.
// A Chat Run is no Task Run: its record names a Conversation, and the URL is replaced with that one.
export function TaskRun({ id }) {
  const url = `/api/runs/${id}`;
  const [r, error] = useJSON(url, cached(url) && live(cached(url)) ? 5000 : null); // a live Run's state, cost and item move
  const agents = useJSON("/api/agents", 5000)[0] ?? [];
  const [missing, setMissing] = useState(false);
  useEffect(() => { prefetch(url).then((x) => setMissing(x === null), () => {}); }, [url]);
  const chat = r?.conversation != null;
  useEffect(() => { if (chat) redirect(`/chat/${r.conversation}`); }, [chat]);
  const stream = useStream(r && live(r) && !chat ? r.id : null, refresh);
  const items = (r && live(r) && stream.length ? stream : r?.transcript ?? []).filter(Boolean);
  const log = useRef();
  useEffect(() => { if (log.current && r) log.current.scrollTop = log.current.scrollHeight; }, [items.length, items.at(-1)?.result]); // the outcome is at the end
  if (chat) return null;
  if (missing) return <Gone what={`Task Run #${id}`} see={["/runs", "the latest Task Runs"]} />;
  const a = agents.find((x) => x.name === r?.agent);
  return (
    <section className="pi" aria-label={`Task Run ${id}`}>
      <div className="pi-log" ref={log}>
        <div className="pi-muted pi-start">
          <span>{r ? <>{r.agent}, {a?.title ?? a?.role} · Task Run {r.id} · {r.item_url ? <a href={r.item_url}>{r.repo}#{r.issue}</a> : "no item"} · {r.trigger ?? "manual"}</> : loading("Task Run", error)}</span>
          <a href="/runs" onClick={close("/runs")} className="pi-close">close</a>
        </div>
        {items.map((it, i) => <Item key={i} it={it} task={i === 0} />)}
        {r && live(r) && <div className="pi-working pi-muted">⠋ Working…</div>}
        {r?.transcript_expired && <div className="pi-custom">Transcript expired after {r.retention_days} days.</div>}
        {r?.exit_reason && <div className="pi-custom"><span className="pi-label">ended</span> {r.exit_reason === "settled" ? "finished" : r.exit_reason}</div>}
      </div>
      <div className="pi-editor pi-readonly">
        <span>{r && live(r) ? "A Task Run takes no messages; it works from its issue." : "Finished. A Task Run takes no messages."}</span>
        {r && live(r) && <button className="pi-cancel" onClick={() => ask(cancelConfirm(r.id))}>cancel</button>}
      </div>
      <Footer left={r ? `${r.state.replace("_", " ")} · ${duration(r)} · ${usd(r.cost)}` : ""} model={a?.model} />
    </section>
  );
}

const k = (n) => (n < 1000 ? `${n}` : n < 1e6 ? `${(n / 1000).toFixed(1)}k` : `${(n / 1e6).toFixed(1)}M`);

// A Conversation: its history (the session file as it was when the live Chat Run began, so nothing shows twice), then the Run's own transcript, drawn from its saved
// copy until the stream replays it, so a live Conversation never opens empty. A message goes to the Run, which stays up between messages, so the stream is opened once per Run.
// The composer is focused on open; Esc in it moves focus to the line, and `/` in it is text.
export function Conversation({ id }) {
  const url = `/api/conversations/${id}`;
  const [c, loadError] = useJSON(url);
  const agents = useJSON("/api/agents", 5000)[0] ?? [];
  const [missing, setMissing] = useState(false);
  useEffect(() => { prefetch(url).then((x) => setMissing(x === null), () => {}); }, [url]);
  const [sent, setSent] = useState(null); // the Run a message went to, until its stream ends
  const [text, setText] = useDraft(`chat:${id}`, "");
  const [error, setError] = useState(null);
  const runId = sent ?? c?.run ?? null;
  const stream = useStream(runId, () => (setSent(null), refresh()));
  const [run] = useJSON(runId ? `/api/runs/${runId}` : null, 5000);
  const all = [...(c?.history ?? []), ...(stream.length ? stream : run?.transcript ?? [])].filter(Boolean);
  const last = all.at(-1);
  const log = useRef(), box = useRef();
  useEffect(() => box.current?.focus({ preventScroll: !matchMedia("(max-width: 760px)").matches }), []); // in the one column the composer is below the tree
  useEffect(() => { if (log.current) log.current.scrollTop = log.current.scrollHeight; }, [all.length, last?.result, last?.answer]);
  if (missing) return <Gone what={`Conversation #${id}`} see={["/chat", "the Conversations"]} />;
  const a = agents.find((x) => x.name === c?.agent);
  const say = () => {
    const t = text.trim();
    if (!t) return;
    setText("");
    post(`${url}/messages`, { text: t }).then((r) => (r.ok ? r.json() : failure(r)))
      .then((m) => (setError(null), setSent(m.run), refresh()), (e) => (setError(e.message), setText((x) => x || t)));
  };
  // Busy: a tool call has no result yet, or the Operator's message has no reply.
  const working = runId != null && last && ((last.type === "tool_call" && last.result == null) || (last.type === "message" && last.role === "user"));
  return (
    <section className="pi" aria-label={`Conversation ${id}`}>
      <div className="pi-log" ref={log}>
        <div className="pi-muted pi-start">
          <span>{c ? `${c.agent}, ${a?.title ?? a?.role} · Conversation ${id} · started ${c.created_at.slice(0, 16).replace("T", " ")} UTC` : loading("Conversation", loadError)}</span>
          <span>
            {run && live(run) && <button className="pi-cancel" onClick={() => ask(cancelConfirm(run.id, true))}>cancel</button>}{" "}
            <a href="/chat" onClick={close("/chat")} className="pi-close">close</a>
          </span>
        </div>
        {all.map((it, i) => <Item key={i} it={it} conv={id} />)}
        {working && <div className="pi-working pi-muted">⠋ Working…</div>}
        {error && <div className="pi-custom">Could not send: {error}</div>}
      </div>
      <div className="pi-editor">
        <textarea ref={box} rows={Math.min(8, Math.max(1, text.split("\n").length))} value={text} aria-label={`Message to ${c?.agent ?? "the Agent"}`}
          placeholder={`Write to ${c?.agent ?? "the Agent"} · Enter sends · Shift+Enter new line · Esc leaves for the line`}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) (e.preventDefault(), say());
            else if (e.key === "Escape") document.querySelector(".line input").focus();
          }} />
      </div>
      <Footer left={run && live(run) ? `${c.agent} is here · ${k(run.tokens ?? 0)} tokens · ${usd(run.cost ?? 0)} since it joined` : `${c?.agent ?? "the Agent"} is away · your next message brings it back`} model={a?.model} />
    </section>
  );
}
