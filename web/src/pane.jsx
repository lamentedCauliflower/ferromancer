// The Pi-style pane (ported from the prototype's PiChat): the transcript like Pi's terminal, a tool call a box shaded by how it went, the footer. Here the
// Task Run's half, read only; ticket 06 adds the Conversation's (its composer, questions, Markdown) over the same `Item` and `Tool`.
import { useEffect, useRef, useState } from "react";
import { ask } from "./confirm.js";
import { click, prefetch, redirect, refresh, useJSON, useStream } from "./data.js";
import { cancelConfirm, live } from "./line.js";
import { duration } from "./runs.jsx";

const PREVIEW = 5; // Pi's BASH_PREVIEW_LINES

// A tool call: the last 5 lines of its output, all of them once clicked.
function Tool({ it }) {
  const [open, setOpen] = useState(false);
  const lines = it.result == null ? [] : it.result.replace(/\n+$/, "").split("\n");
  const hidden = open ? 0 : Math.max(0, lines.length - PREVIEW);
  const title = it.name === "bash" ? `$ ${it.args?.command ?? "..."}` : `${it.name} ${it.args ? JSON.stringify(it.args) : ""}`;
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

// One entry of a transcript. `task`: the first prompt of a Task Run, which is the task.
// ponytail: the Agent's text is plain until ticket 06 brings the Markdown renderer.
export function Item({ it, task }) {
  if (it.type === "message") {
    if (task && it.role === "user") return <div className="pi-custom"><span className="pi-label">the task</span> {it.text}</div>;
    return it.role === "user" ? <div className="pi-user">{it.text}</div> : <div className="pi-asst">{it.text}</div>;
  }
  return <Tool it={it} />;
}

const usd = (x) => (x == null ? "-" : `$${x.toFixed(4)}`);

// A Task Run, read only: it works from its issue or pull request, so where a Conversation has its editor this says so, and the footer sits in the same place.
// A Chat Run is no Task Run: its record names a Conversation, and the URL is replaced with that one.
export function TaskRun({ id }) {
  const url = `/api/runs/${id}`;
  const r = useJSON(url);
  const agents = useJSON("/api/agents", 5000) ?? [];
  const [missing, setMissing] = useState(false);
  useEffect(() => { prefetch(url).then((x) => setMissing(x === null), () => {}); }, [url]);
  const chat = r?.conversation != null;
  useEffect(() => { if (chat) redirect(`/chat/${r.conversation}`); }, [chat]);
  const stream = useStream(r && live(r) && !chat ? r.id : null, refresh);
  const items = (r && live(r) && stream.length ? stream : r?.transcript ?? []).filter(Boolean);
  const log = useRef();
  useEffect(() => { if (log.current && r && live(r)) log.current.scrollTop = log.current.scrollHeight; }, [items.length, items.at(-1)?.result]);
  if (chat) return null;
  if (missing) return <section className="pi"><div className="pi-log"><div className="pi-start"><span>No Task Run #{id} in this Ferro. <a href="/" onClick={click("/")}>See the latest Task Runs</a>.</span></div></div></section>;
  const a = agents.find((x) => x.name === r?.agent);
  return (
    <section className="pi" aria-label={`Task Run ${id}`}>
      <div className="pi-log" ref={log}>
        <div className="pi-muted pi-start">
          <span>{r ? <>{r.agent}, {a?.title ?? a?.role} · Task Run {r.id} · {r.item_url ? <a href={r.item_url}>{r.repo}#{r.issue}</a> : "no item"} · {r.trigger ?? "manual"}</> : "Loading…"}</span>
          <a href="/" onClick={click("/")} className="pi-close">close</a>
        </div>
        {items.map((it, i) => <Item key={i} it={it} task={i === 0} />)}
        {r && live(r) && <div className="pi-working pi-muted">⠋ Working...</div>}
        {r?.transcript_expired && <div className="pi-custom">Transcript expired after {r.retention_days} days.</div>}
        {r?.exit_reason && <div className="pi-custom"><span className="pi-label">ended</span> {r.exit_reason}</div>}
      </div>
      <div className="pi-editor pi-readonly">
        <span>{r && live(r) ? "A Task Run takes no messages; it works from its issue." : "Finished. A Task Run takes no messages."}</span>
        {r && live(r) && <button className="pi-cancel" onClick={() => ask(cancelConfirm(r.id))}>cancel</button>}
      </div>
      <div className="pi-footer">
        <div className="pi-footer-row">
          <span>{r ? `${r.state.replace("_", " ")} · ${duration(r)} · ${usd(r.cost)}` : ""}</span>
          <span>{a?.model}</span>
        </div>
      </div>
    </section>
  );
}
