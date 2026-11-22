// PROTOTYPE, throw away. F's Conversation pane: a traditional chat, laid out after Pi's terminal (the Operator's message on a
// block, the Agent's Markdown bare, each tool call a box shaded by how it went with its last 5 lines of output, the editor
// between two rules, a footer with cost and model) but in F's own earth colours (pichat.css), not Pi's theme.
import { useEffect, useRef, useState } from "react";
import { Markdown } from "@astryxdesign/core/Markdown";
import { useJSON, useStream, send, sure, go, click, live, secs, dur, usd } from "./data.js";
import "./pichat.css";

const PREVIEW = 5; // BASH_PREVIEW_LINES

function Tool({ it }) {
  const [open, setOpen] = useState(false);
  const lines = it.result == null ? [] : it.result.split("\n");
  const hidden = open ? 0 : Math.max(0, lines.length - PREVIEW);
  const title = it.name === "bash" ? `$ ${it.args?.command ?? "..."}` : `${it.name} ${it.args ? JSON.stringify(it.args) : ""}`;
  return (
    <div className={`pi-tool ${it.result == null ? "pending" : it.is_error ? "err" : "ok"}`} onClick={() => hidden || open ? setOpen(!open) : null}>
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

// ask_operator, drawn as Pi's selector: a list under a rule, the chosen line marked with → in the accent colour.
function Ask({ q, conv }) {
  const [sel, setSel] = useState(0);
  const opts = q.kind === "choice" ? q.options : q.kind === "confirm" ? ["Yes", "No"] : [];
  const [v, setV] = useState("");
  const answer = (body) => send(`/api/conversations/${conv}/questions/${encodeURIComponent(q.id)}/answer`, "POST", body);
  const pick = (i) => answer(q.kind === "confirm" ? { confirmed: i === 0 } : { value: opts[i] });
  if (q.answer) {
    const a = q.answer.value ?? (q.answer.cancelled ? "cancelled" : q.answer.confirmed ? "Yes" : "No");
    return <div className="pi-custom"><span className="pi-label">asked</span> {q.title} <span className="pi-muted">→</span> {a}</div>;
  }
  const key = (e) => {
    if (e.key === "ArrowDown") (e.preventDefault(), setSel((s) => Math.min(s + 1, opts.length - 1)));
    else if (e.key === "ArrowUp") (e.preventDefault(), setSel((s) => Math.max(s - 1, 0)));
    else if (e.key === "Enter" && opts.length) (e.preventDefault(), pick(sel));
    else if (e.key === "Escape") answer({ cancelled: true });
  };
  return (
    <div className="pi-ask" tabIndex={0} onKeyDown={key} autoFocus>
      <div className="pi-ask-title">{q.title}</div>
      {opts.map((o, i) => <div key={o} className={`pi-opt ${i === sel ? "on" : ""}`} onMouseEnter={() => setSel(i)} onClick={() => pick(i)}>{i === sel ? "→ " : "  "}{o}</div>)}
      {q.kind === "text" && <input className="pi-ask-input" value={v} onChange={(e) => setV(e.target.value)} onKeyDown={(e) => e.key === "Enter" && v && answer({ value: v })} placeholder="type the answer, Enter" />}
      <div className="pi-ask-hint">↑ ↓ and Enter, or click · Esc leaves it unanswered</div>
    </div>
  );
}

function Item({ it, conv, task }) {
  if (it.type === "message") {
    if (task && it.role === "user") return <div className="pi-custom"><span className="pi-label">the task</span> {it.text}</div>;
    return it.role === "user"
      ? <div className="pi-user">{it.text}</div>
      : <div className="pi-asst"><Markdown>{it.text}</Markdown></div>;
  }
  if (it.type === "question") return <Ask q={it} conv={conv} />;
  return <Tool it={it} />;
}

const k = (n) => (n < 1000 ? `${n}` : n < 1e6 ? `${(n / 1000).toFixed(1)}k` : `${(n / 1e6).toFixed(1)}M`);

export function PiChat({ id, agents }) {
  const { data: c } = useJSON(`/api/conversations/${id}`);
  const [run, setRun] = useState(null);
  const runId = run ?? c?.run;
  const stream = useStream(runId);
  const info = useJSON(runId ? `/api/runs/${runId}` : null);
  const [text, setText] = useState("");
  const log = useRef(), box = useRef();
  useEffect(() => box.current?.focus({ preventScroll: true }), []);
  // Until the live stream replays, draw the Run's saved transcript, so a live chat never opens empty.
  const all = [...(c?.history ?? []), ...(stream.length ? stream : info.data?.transcript ?? [])].filter(Boolean);
  const last = all.at(-1);
  useEffect(() => { if (log.current) log.current.scrollTop = log.current.scrollHeight; }, [all.length, last?.result, last?.answer]);
  useEffect(() => { info.reload(); }, [all.length]);
  const a = agents.find((x) => x.name === c?.agent);
  const [provider, model] = (a?.model ?? "/").split("/");
  const say = () => {
    const t = text.trim();
    if (!t) return;
    setText("");
    send(`/api/conversations/${id}/messages`, "POST", { text: t }).then((m) => setRun(m.run));
  };
  const working = last && ((last.type === "tool_call" && last.result == null) || (last.type === "message" && last.role === "user"));
  return (
    <section className="pi" aria-label={`Conversation ${id}`}>
      <div className="pi-log" ref={log}>
        <div className="pi-muted pi-start"><span>{c ? `${c.agent}, ${a?.title ?? a?.role} · Conversation ${id} · started ${c.created_at.slice(0, 16).replace("T", " ")} UTC` : ""}</span><a href="/chat" onClick={click("/chat")} className="pi-close">close</a></div>
        {all.map((it, i) => <Item key={i} it={it} conv={id} />)}
        {working && <div className="pi-working pi-muted">⠋ Working...</div>}
      </div>
      <div className="pi-editor">
        <textarea placeholder={`Write to ${c?.agent ?? "the Agent"} · Enter sends · Shift+Enter new line · Esc closes`} rows={Math.min(8, Math.max(1, text.split("\n").length))} ref={box} value={text} aria-label={`Message to ${c?.agent ?? "the Agent"}`}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); say(); } else if (e.key === "Escape" && !text) go("/chat"); }} />
      </div>
      <div className="pi-footer">
                <div className="pi-footer-row">
          <span>{info.data && live(info.data) ? `${c.agent} is here · ${k(info.data.tokens ?? 0)} tokens · $${(info.data.cost ?? 0).toFixed(3)} since it joined` : `${c?.agent ?? "the Agent"} is away · your next message brings it back`}</span>
          <span>({provider}) {model}</span>
        </div>
      </div>
    </section>
  );
}

// A Task Run in the same pane, read only: it works from its issue or pull request, so there is nowhere to type. Where a
// Conversation has its editor, a Task Run says so, so the bottom of the pane sits in the same place on both.
export function PiRun({ id, agents, now }) {
  const { data: r, error, reload } = useJSON(`/api/runs/${id}`);
  const stream = useStream(r && live(r) ? r.id : null, reload);
  const log = useRef();
  // A chat is a Conversation, not a Task Run: a chat's Run number opens its Conversation.
  useEffect(() => { if (r?.conversation) { history.replaceState(null, "", `/chat/${r.conversation}${location.search}`); dispatchEvent(new PopStateEvent("popstate")); } }, [r?.conversation]);
  const all = (r && live(r) && stream.length ? stream : r?.transcript ?? []).filter(Boolean);
  const last = all.at(-1);
  useEffect(() => { if (log.current && r && live(r)) log.current.scrollTop = log.current.scrollHeight; }, [all.length, last?.result]);
  const a = agents.find((x) => x.name === r?.agent);
  const [provider, model] = (a?.model ?? "/").split("/");
  if (error) return <section className="pi"><div className="pi-log"><div className="pi-start"><span>No Task Run #{id} in this Ferro. <a href="/" onClick={click("/")}>See the latest Task Runs</a>.</span></div></div></section>;
  return (
    <section className="pi" aria-label={`Task Run ${id}`}>
      <div className="pi-log" ref={log}>
        <div className="pi-muted pi-start">
          <span>{r ? <>{r.agent}, {a?.title ?? a?.role} · Task Run {r.id} · <a href={r.item_url}>{r.repo}#{r.issue}</a> · {r.trigger}</> : ""}</span>
          <a href="/" onClick={click("/")} className="pi-close">close</a>
        </div>
        {all.map((it, i) => <Item key={i} it={it} task />)}
        {r && live(r) && <div className="pi-working pi-muted">⠋ Working...</div>}
        {r?.transcript_expired && <div className="pi-custom">Transcript removed after {r.retention_days} day(s).</div>}
        {r?.exit_reason && <div className="pi-custom"><span className="pi-label">ended</span> {r.exit_reason}</div>}
      </div>
      <div className="pi-editor pi-readonly">
        <span>{r && live(r) ? "A Task Run takes no messages; it works from its issue." : "Finished. A Task Run takes no messages."}</span>
        {r && live(r) && <button className="pi-cancel" onClick={() => sure.cancel(r.id) && send(`/api/runs/${r.id}/cancel`, "POST")}>cancel</button>}
      </div>
      <div className="pi-footer">
        <div className="pi-footer-row">
          <span>{r ? `${r.state.replace("_", " ")} · ${dur(secs(r, now))} · ${usd(r.cost)}` : ""}</span>
          <span>({provider}) {model}</span>
        </div>
      </div>
    </section>
  );
}
