// PROTOTYPE, throw away. Variant D, "Night field": the Agents are a family (each names who it reports to, and Escalations climb to
// the Operator), so the page is that family tree, small, in a large dark field, like cabin lights seen across a valley in polar night.
// A light's brightness is its work: lit while a Run goes (it flares on each step), dim when idle, out (a ring) when paused, clay red
// when broken. The field stays empty while nothing needs you. Pick a light to read about it beside the tree.
import { useEffect, useRef, useState } from "react";
import { Markdown } from "@astryxdesign/core/Markdown";
import { useJSON, useStream, useNow, send, sure, live, secs, dur, usd, item, ROLES, route, go, click } from "./data.js";
import "./field.css";

const A = ({ to, children, ...rest }) => <a href={to} onClick={click(to)} {...rest}>{children}</a>;
export const SX = 132, SY = 118;

export function layout(agents) {
  const names = new Set(agents.map((a) => a.name));
  const kids = {};
  [...agents].sort((x, y) => ROLES.indexOf(x.role) - ROLES.indexOf(y.role)).forEach((a) => (kids[names.has(a.reports_to) ? a.reports_to : "@op"] ??= []).push(a.name));
  const pos = {};
  let x = 0;
  const place = (n, d) => {
    const ch = kids[n] ?? [];
    ch.forEach((c) => place(c, d + 1));
    pos[n] = { x: ch.length ? (pos[ch[0]].x + pos[ch.at(-1)].x) / 2 : x++, y: d };
  };
  place("@op", 0);
  return { pos, kids, w: x, h: Math.max(...Object.values(pos).map((p) => p.y)) + 1 };
}

// A live Run's light flares on every new step of its transcript.
function Flare({ runId }) {
  const items = useStream(runId);
  return <span key={items.length} className="pd-flare" />;
}

export function Light({ a, p, runs, need, on, hint }) {
  const going = runs.filter((r) => r.agent === a.name && live(r));
  const state = !a.healthy ? "broken" : a.paused ? "out" : going.length ? "lit" : "dim";
  return (
    <A to={`/agents/${a.name}`} className={`pd-node ${state} ${on ? "on" : ""} ${hint ? "hint" : ""}`} style={{ left: p.x * SX, top: p.y * SY }} title={`${a.name}, ${a.title} (${a.role})`}>
      <span className="pd-name">{a.name}</span>
      <span className="pd-title">{a.title}</span>
      <span className="pd-dot" style={{ "--n": going.length }}>{going.map((r) => <Flare key={r.id} runId={r.id} />)}</span>
      {need && <span className="pd-need">{need}</span>}
    </A>
  );
}

function Step({ it }) {
  const [open, setOpen] = useState(false);
  if (it.type === "message") return <div className={`pd-msg ${it.role}`}>{it.role === "user" ? it.text : <Markdown>{it.text}</Markdown>}</div>;
  if (it.type === "question") return null;
  if (it.name === "memory") return <div className="pd-msg note">Chat Memory {it.is_error ? "not saved" : "updated"}: {it.result}</div>;
  return <div className={`pd-call ${it.is_error ? "err" : ""} ${it.result == null ? "busy" : ""}`} onClick={() => setOpen(!open)}>{it.args?.command ?? it.name}{open && it.result != null && <pre>{it.result}</pre>}</div>;
}

export function RunNote({ id, now }) {
  const { data: r, error, reload } = useJSON(`/api/runs/${id}`);
  const stream = useStream(r && live(r) ? r.id : null, reload);
  // A chat is a Conversation, not a Run: a Chat Run's number opens its Conversation.
  useEffect(() => { if (r?.conversation) { history.replaceState(null, "", `/chat/${r.conversation}${location.search}`); dispatchEvent(new PopStateEvent("popstate")); } }, [r?.conversation]);
  if (error) return <><h2>No Task Run #{id}</h2><p className="pd-quiet">This Ferro has no Task Run with that number. <A to="/">See the latest Task Runs</A>.</p></>;
  if (!r) return null;
  return (
    <>
      <h2>Task Run {r.id}</h2>
      <p className="pd-quiet"><A to={`/agents/${r.agent}`}>{r.agent}</A> · {r.trigger ? <><a href={r.item_url}>{r.repo}#{r.issue}</a> · {r.trigger}</> : "chat"} · {r.state.replace("_", " ")} · {dur(secs(r, now))} · {usd(r.cost)}</p>
      {r.exit_reason && <p className="pd-quiet">{r.exit_reason}</p>}
      {live(r) && <button className="pd-btn" onClick={() => sure.cancel(r.id) && send(`/api/runs/${r.id}/cancel`, "POST").then(reload)}>cancel</button>}
      {r.transcript_expired && <p className="pd-quiet">Transcript removed after {r.retention_days} day(s).</p>}
      {(live(r) ? stream : r.transcript ?? []).filter(Boolean).map((it, i) => <Step key={i} it={it} />)}
    </>
  );
}

export function AgentNote({ name, now, refresh }) {
  const { data: a, error, reload } = useJSON(`/api/agents/${name}`);
  const mem = useJSON(a?.chatable ? `/api/agents/${name}/memory` : null);
  const convs = (useJSON(a?.chatable ? "/api/conversations" : null).data ?? []).filter((c) => c.agent === name);
  const [text, setText] = useState(null);
  if (error) return <><h2>No Agent called {name}</h2><p className="pd-quiet">Nobody by that name works in this Ferro. <A to="/agents">See all Agents</A>.</p></>;
  if (!a) return null;
  const cap = a.limits.daily_cost_cap, m = mem.data, v = text ?? m?.content ?? "", size = new TextEncoder().encode(v).length;
  return (
    <>
      <h2>{a.name}</h2>
      <p>{a.description}</p>
      <p className="pd-quiet">{a.title} · {a.role} · {a.model} · reports to {a.reports_to ?? "you"} · {usd(a.spent_today)}{cap != null ? ` of ${usd(cap)}` : ""} today · timeout {dur(a.limits.run_timeout)} · {a.limits.max_concurrent_runs != null ? `${a.limits.max_concurrent_runs} Runs at once` : "Runs at once up to the Ferro's cap"}</p>
      {a.paused && <p className="pd-clay">Its light is out until {a.paused_until.slice(11, 16)} UTC: today's cap is spent. <button className="pd-btn clay" onClick={() => sure.unpause(name) && send(`/api/agents/${name}/unpause`, "POST").then(() => (reload(), refresh()))}>unpause</button></p>}
      {!a.healthy && <p className="pd-clay">Broken: {a.reason}</p>}
      <h3>task runs</h3>
      {a.runs.filter((r) => r.trigger).map((r) => <A key={r.id} to={`/runs/${r.id}`} className={`pd-run s-${r.state}`}><span>{r.id}</span><span>{item(r)}</span><span>{r.state.replace("_", " ")}</span><span>{dur(secs(r, now))}</span></A>)}
      {a.chatable && (
        <>
          <h3>conversations <button className="pd-btn" onClick={() => send("/api/conversations", "POST", { agent: name }).then((c) => go(`/chat/${c.id}`))}>new</button></h3>
          {convs.map((c) => <A key={c.id} to={`/chat/${c.id}`} className="pd-run conv"><span>{c.id}</span><span>{c.title ?? "(nothing yet)"}</span></A>)}
          {m && <>
            <h3>chat memory · {m.last_change?.conversation ? <A to={`/chat/${m.last_change.conversation}`}>from {m.last_change.conversation}</A> : m.last_change ? "by you" : "empty"}</h3>
            <textarea rows={7} value={v} onChange={(e) => setText(e.target.value)} />
            <p className="pd-quiet">{size} / {m.max_bytes} bytes{text != null && text !== m.content ? <span className="pd-clay"> · not saved yet</span> : ""} <button className="pd-btn" disabled={size > m.max_bytes || text == null} onClick={() => send(`/api/agents/${name}/memory`, "PUT", { content: v }).then(() => (setText(null), mem.reload()))}>save</button></p>
          </>}
        </>
      )}
    </>
  );
}

export function ChatNote({ id, run: given, bare }) {
  const { data: c } = useJSON(`/api/conversations/${id}`);
  const [run, setRun] = useState(null);
  const stream = useStream(given ?? run ?? c?.run);
  const [text, setText] = useState("");
  const box = useRef();
  const all = [...(c?.history ?? []), ...stream].filter(Boolean);
  useEffect(() => { const n = box.current?.closest(".pd-note"); if (n) n.scrollTop = n.scrollHeight; }, [all.length]);
  const answer = (q, body) => send(`/api/conversations/${id}/questions/${encodeURIComponent(q.id)}/answer`, "POST", body);
  return (
    <div ref={box}>
      <h2>with {c?.agent}</h2>
      {all.map((it, i) => it.type !== "question" ? <Step key={i} it={it} /> : it.answer
        ? <div key={i} className="pd-msg note">{it.title}: {it.answer.value ?? (it.answer.cancelled ? "not answered" : it.answer.confirmed ? "yes" : "no")}</div>
        : <div key={i} className="pd-ask"><p>{it.title}</p>{(it.kind === "choice" ? it.options : it.kind === "confirm" ? ["yes", "no"] : []).map((o) => <button key={o} className="pd-btn clay" onClick={() => answer(it, it.kind === "confirm" ? { confirmed: o === "yes" } : { value: o })}>{o}</button>)}<button className="pd-btn" onClick={() => answer(it, { cancelled: true })}>leave it</button></div>)}
      {!bare && <form className="pd-say" onSubmit={(e) => (e.preventDefault(), text.trim() && send(`/api/conversations/${id}/messages`, "POST", { text }).then((m) => (setRun(m.run), setText(""))))}>
        <input value={text} onChange={(e) => setText(e.target.value)} placeholder={`say to ${c?.agent ?? "the Agent"}`} aria-label="Message" />
      </form>}
    </div>
  );
}

export default function VariantField({ path }) {
  const r = route(path);
  const now = useNow();
  const { data: agents, reload } = useJSON("/api/agents");
  const runs = useJSON("/api/runs?limit=40");
  const convs = useJSON("/api/conversations").data ?? [];
  const esc = useJSON("/api/escalations").data;
  const focusRun = useJSON(r.view === "run" ? `/api/runs/${r.id}` : null).data;
  const focusChat = useJSON(r.view === "chat" ? `/api/conversations/${r.id}` : null).data;
  const [asks, setAsks] = useState([]);
  useEffect(() => { const t = setInterval(runs.reload, 5000); return () => clearInterval(t); }, []);
  // ponytail: per-Conversation fan-out; one pending-questions endpoint would replace it.
  useEffect(() => {
    Promise.all(convs.slice(0, 4).map((c) => fetch(`/api/conversations/${c.id}/questions`).then((x) => x.json()).then((qs) => qs.map((q) => ({ ...q, c })))))
      .then((xs) => setAsks(xs.flat()));
  }, [convs.length, path]);
  if (!agents) return <div className="pd" />;
  const all = runs.data?.runs ?? [];
  const { pos, kids, w, h } = layout(agents);
  const on = r.view === "agent" ? r.id : focusRun?.agent ?? focusChat?.agent;
  const lines = Object.entries(kids).flatMap(([p, cs]) => cs.map((c) => {
    const a = pos[p], b = pos[c], mid = a.y * SY + 34;
    return <path key={c} d={`M${a.x * SX},${a.y * SY + 8} V${mid} H${b.x * SX} V${b.y * SY - 58}`} />;
  }));
  const need = (a) => (!a.healthy ? "broken" : a.paused ? "paused" : asks.some((q) => q.c.agent === a.name) ? "asks you" : null);
  const nEsc = esc ? esc.issues + esc.pulls : 0;
  const note = r.view === "run" ? <RunNote id={r.id} now={now} key={r.id} />
    : r.view === "agent" ? <AgentNote name={r.id} now={now} refresh={reload} key={r.id} />
    : r.view === "chat" ? <ChatNote id={r.id} key={r.id} />
    : r.view === "chats" ? <><h2>conversations</h2>{convs.map((c) => <A key={c.id} to={`/chat/${c.id}`} className="pd-run conv"><span>{c.agent}</span><span>{c.title ?? "(nothing yet)"}</span></A>)}<p>{agents.filter((a) => a.chatable).map((a) => <button key={a.name} className="pd-btn" onClick={() => send("/api/conversations", "POST", { agent: a.name }).then((c) => go(`/chat/${c.id}`))}>new with {a.name}</button>)}</p></>
    : r.view === "agents" ? <><h2>the family</h2>{agents.map((a) => <A key={a.name} to={`/agents/${a.name}`} className="pd-run agent"><span>{a.name}</span><span>{a.title}</span><span>{need(a) ?? (all.some((x) => x.agent === a.name && live(x)) ? "working" : "idle")}</span></A>)}</>
    : asks.length ? <>{asks.map((q) => <p key={q.id} className="pd-clay"><A to={`/chat/${q.c.id}`}>{q.c.agent} asks: {q.title}</A></p>)}</> : null;
  return (
    <div className="pd">
      <header className="pd-top">
        <A to="/">ferro</A>
        <span>{new Date(now).toISOString().slice(11, 16)} UTC</span>
        <A to="/agents">family</A><A to="/chat">conversations</A>
        <button onClick={() => fetch("/auth/logout", { method: "POST" }).then(() => alert("Signed out (prototype)."))}>sign out</button>
      </header>
      <div className="pd-tree" style={{ width: (w - 1) * SX, height: h * SY }}>
        <svg className="pd-lines" style={{ width: w * SX + 40, height: h * SY + 40 }}>{lines}</svg>
        <span className={`pd-node op ${nEsc ? "need" : ""}`} style={{ left: pos["@op"].x * SX, top: 0 }}>
          <span className="pd-name">you</span>
          <span className="pd-dot" />
          {nEsc > 0 && <span className="pd-need"><a href="/gitea/issues?type=assigned&state=open">{esc.issues} issues</a> · <a href="/gitea/pulls?type=assigned&state=open">{esc.pulls} pr</a> in Gitea</span>}
        </span>
        {agents.map((a) => <Light key={a.name} a={a} p={pos[a.name]} runs={all} need={need(a)} on={on === a.name} />)}
      </div>
      {note && <aside className="pd-note">{note}</aside>}
      <footer className="pd-ticker">
        {all.filter((x) => !live(x)).slice(0, 6).map((x) => <A key={x.id} to={`/runs/${x.id}`} className={`s-${x.state}`}>{x.id} {x.agent} {x.state.replace("_", " ")}</A>)}
      </footer>
    </div>
  );
}
