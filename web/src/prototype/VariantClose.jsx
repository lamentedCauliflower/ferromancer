// PROTOTYPE, throw away. Variant E, "Close-up": watching an Agent work is mostly listening to it think aloud, one step at a time,
// so the page shows one step, very close: the newest line of one Run in a large old-style serif, like subtitles, with the two before it
// fading above. ↑ ↓ step through the transcript; End goes back to live. The live Runs sit along the bottom edge; [ and ] tune between
// them. Whatever needs the Operator is circled in ballpoint, the way you would circle it on a printout.
import { useEffect, useMemo, useState } from "react";
import { useJSON, useStream, useNow, send, live, secs, dur, usd, item, ROLES, route, go, click } from "./data.js";
import "./close.css";

const A = ({ to, children, ...rest }) => <a href={to} onClick={click(to)} {...rest}>{children}</a>;

// A hand-drawn loop: a little more than one turn, its radius drifting, never closing on itself.
function loop(seed) {
  let s = seed * 9301 + 49297;
  const r = () => ((s = (s * 9301 + 49297) % 233280) / 233280);
  const a0 = r() * 6.28, turns = 1.12 + r() * 0.15, pts = [];
  for (let i = 0; i <= 64; i++) {
    const t = a0 + (i / 64) * turns * 6.283, k = 1 + (r() - 0.5) * 0.05 + (i / 64) * 0.06;
    pts.push(`${(50 + 50 * k * Math.cos(t)).toFixed(1)},${(50 + 50 * k * Math.sin(t)).toFixed(1)}`);
  }
  return `M${pts.join(" L")}`;
}
function Circled({ children, on = true, seed = 1 }) {
  const d = useMemo(() => loop(seed), [seed]);
  return <span className="pe-circ">{children}{on && <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true"><path d={d} /></svg>}</span>;
}
const stroke = (seed) => { let s = seed; const r = () => ((s = (s * 9301 + 49297) % 233280) / 233280); return `M0,${5 + r() * 3} C30,${2 + r() * 6} 60,${3 + r() * 5} 100,${4 + r() * 4}`; };

const words = (it) => it.type === "message" ? it.text : it.type === "question" ? it.title : it.name === "memory" ? `Chat Memory: ${it.result ?? "…"}` : it.args?.command ?? it.name;
const size = (t) => (t.length < 34 ? "big" : t.length < 90 ? "mid" : t.length < 220 ? "small" : "tiny");

function Close({ it, conv }) {
  const t = words(it);
  const answer = (body) => send(`/api/conversations/${conv}/questions/${encodeURIComponent(it.id)}/answer`, "POST", body);
  if (it.type === "question" && !it.answer) {
    return (
      <div className="pe-close">
        <p className="pe-kind">asks you</p>
        <Circled seed={7}><p className={`pe-line ${size(t)}`}>{t}</p></Circled>
        <p className="pe-opts">{(it.kind === "choice" ? it.options : it.kind === "confirm" ? ["Yes", "No"] : []).map((o) => <button key={o} onClick={() => answer(it.kind === "confirm" ? { confirmed: o === "Yes" } : { value: o })}>{o}</button>)}<button className="quiet" onClick={() => answer({ cancelled: true })}>leave it unanswered</button></p>
      </div>
    );
  }
  return (
    <div className="pe-close">
      <p className="pe-kind">{it.type === "message" ? (it.role === "user" ? "said to it" : "it says") : it.type === "question" ? `you answered ${it.answer.value ?? (it.answer.cancelled ? "nothing" : it.answer.confirmed ? "yes" : "no")}` : it.result == null ? "running" : it.is_error ? "failed" : "ran"}</p>
      <p className={`pe-line ${size(t)} ${it.type === "tool_call" ? "cmd" : ""} ${it.is_error ? "err" : ""}`}>{t}</p>
      {it.type === "tool_call" && it.result != null && <pre className="pe-result">{it.result.split("\n").slice(0, 5).join("\n")}</pre>}
    </div>
  );
}

function Transcript({ items, head, conv, cursor, setCursor }) {
  const xs = items.filter(Boolean);
  const i = cursor == null ? xs.length - 1 : Math.min(cursor, xs.length - 1);
  return (
    <main className="pe-stage">
      <p className="pe-head">{head} · step {i + 1} of {xs.length} {cursor != null && <button onClick={() => setCursor(null)}>back to live</button>}</p>
      <div className="pe-ghosts">{xs.slice(Math.max(0, i - 2), i).map((g, k) => <p key={k} onClick={() => setCursor(i - (i - Math.max(0, i - 2)) + k)}>{words(g).slice(0, 120)}</p>)}</div>
      {xs[i] ? <Close it={xs[i]} conv={conv} key={i} /> : <div className="pe-close"><p className="pe-line mid">Nothing said yet.</p></div>}
    </main>
  );
}

function RunView({ id, now, cursor, setCursor }) {
  const { data: r, reload } = useJSON(`/api/runs/${id}`);
  const stream = useStream(r && live(r) ? r.id : null, reload);
  if (!r) return <main className="pe-stage" />;
  const head = <><A to={`/agents/${r.agent}`}>{r.agent}</A> · {r.trigger ? <a href={r.item_url}>{r.repo}#{r.issue}</a> : "chat"} · {live(r) ? <>{dur(secs(r, now))} <button onClick={() => confirm(`Cancel Run #${r.id}?`) && send(`/api/runs/${r.id}/cancel`, "POST").then(reload)}>cancel</button></> : `${r.state.replace("_", " ")} after ${dur(secs(r))} · ${usd(r.cost)}`}</>;
  if (r.transcript_expired) return <main className="pe-stage"><p className="pe-head">{head}</p><div className="pe-close"><p className="pe-line mid">Its words were deleted after {r.retention_days} day(s). Only this line is kept.</p></div></main>;
  return <Transcript items={live(r) ? stream : r.transcript ?? []} head={head} cursor={cursor} setCursor={setCursor} />;
}

function ChatView({ id, cursor, setCursor }) {
  const { data: c } = useJSON(`/api/conversations/${id}`);
  const [run, setRun] = useState(null);
  const stream = useStream(run ?? c?.run);
  const [text, setText] = useState("");
  return (
    <>
      <Transcript items={[...(c?.history ?? []), ...stream]} head={<>Conversation {id} with <A to={`/agents/${c?.agent}`}>{c?.agent}</A></>} conv={id} cursor={cursor} setCursor={setCursor} />
      <form className="pe-say" onSubmit={(e) => (e.preventDefault(), text.trim() && send(`/api/conversations/${id}/messages`, "POST", { text }).then((m) => (setRun(m.run), setText(""), setCursor(null))))}>
        <input value={text} onChange={(e) => setText(e.target.value)} placeholder={`Reply to ${c?.agent ?? "the Agent"}…`} aria-label="Message" />
      </form>
    </>
  );
}

function AgentView({ name, now, refresh }) {
  const { data: a, reload } = useJSON(`/api/agents/${name}`);
  const mem = useJSON(a?.chatable ? `/api/agents/${name}/memory` : null);
  const [text, setText] = useState(null);
  if (!a) return <main className="pe-stage" />;
  const cap = a.limits.daily_cost_cap, going = a.runs.find(live);
  const line = !a.healthy ? `${a.name} is broken: ${a.reason}.` : a.paused ? `${a.name} has spent ${usd(a.cap_spent)} of its ${usd(cap)} today, and waits.` : going ? `${a.name} is working on ${item(going)}.` : `${a.name} is idle. ${usd(a.spent_today)} spent today.`;
  const m = mem.data, v = text ?? m?.content ?? "", bytes = new TextEncoder().encode(v).length;
  return (
    <main className="pe-stage">
      <p className="pe-head">{a.title} · {a.role} · {a.model} · reports to {a.reports_to ? <A to={`/agents/${a.reports_to}`}>{a.reports_to}</A> : "you"}</p>
      <div className="pe-close">
        <Circled on={a.paused || !a.healthy} seed={a.name.length}><p className={`pe-line ${size(line)}`}>{line}</p></Circled>
        {a.paused && <p className="pe-opts"><button onClick={() => confirm(`Unpause ${name}? It may spend up to its cap again.`) && send(`/api/agents/${name}/unpause`, "POST").then(() => (reload(), refresh()))}>Unpause {name}</button></p>}
      </div>
      <div className="pe-small">
        <p>{a.description} Timeout {dur(a.limits.run_timeout)}; {a.limits.max_concurrent_runs ?? "the Ferro's cap of"} Runs at once; last unpaused {a.last_unpause ? `by ${a.last_unpause.by} at ${a.last_unpause.at.slice(0, 16).replace("T", " ")}` : "never"}.</p>
        <p>Last Runs: {a.runs.map((r, k) => <span key={r.id}>{k ? ", " : ""}<A to={`/runs/${r.id}`} className={`s-${r.state}`}>{r.id} {r.state.replace("_", " ")}</A></span>)}. {a.chatable && <button onClick={() => send("/api/conversations", "POST", { agent: name }).then((c) => go(`/chat/${c.id}`))}>Talk to {name}</button>}</p>
        {m && <>
          <p>Chat Memory, {m.last_change?.conversation ? <>last written in <A to={`/chat/${m.last_change.conversation}`}>Conversation {m.last_change.conversation}</A></> : m.last_change ? "last written by you" : "empty"}:</p>
          <textarea rows={6} value={v} onChange={(e) => setText(e.target.value)} />
          <p>{bytes} of {m.max_bytes} bytes <button disabled={bytes > m.max_bytes || text == null} onClick={() => send(`/api/agents/${name}/memory`, "PUT", { content: v }).then(() => (setText(null), mem.reload()))}>Save</button></p>
        </>}
      </div>
    </main>
  );
}

export default function VariantClose({ path }) {
  const r = route(path);
  const now = useNow();
  const { data: agents, reload } = useJSON("/api/agents");
  const runs = useJSON("/api/runs?limit=40");
  const convs = useJSON("/api/conversations").data ?? [];
  const esc = useJSON("/api/escalations").data;
  const [cursor, setCursor] = useState(null);
  const [index, setIndex] = useState(false);
  const [asks, setAsks] = useState([]);
  useEffect(() => setCursor(null), [path]);
  useEffect(() => { const t = setInterval(runs.reload, 5000); return () => clearInterval(t); }, []);
  // ponytail: per-Conversation fan-out; one pending-questions endpoint would replace it.
  useEffect(() => {
    Promise.all(convs.slice(0, 4).map((c) => fetch(`/api/conversations/${c.id}/questions`).then((x) => x.json()).then((qs) => qs.map((q) => ({ ...q, c })))))
      .then((xs) => setAsks(xs.flat()));
  }, [convs.length, path]);
  const all = runs.data?.runs ?? [];
  const stations = all.filter(live).sort((x, y) => x.id - y.id);
  const chatOf = (run) => convs.find((c) => asks.some((q) => q.run === run.id && q.c.id === c.id));
  const tuned = r.view === "run" ? +r.id : r.view === "runs" ? stations.find((s) => s.trigger)?.id ?? stations[0]?.id : null;
  const tune = (d) => {
    if (!stations.length) return;
    const k = stations.findIndex((s) => s.id === tuned);
    go(`/runs/${stations[(k + d + stations.length) % stations.length].id}`);
  };
  useEffect(() => {
    const on = (e) => {
      if (e.target.closest?.("input, textarea")) return;
      if (e.key === "ArrowUp" || e.key === "k") (e.preventDefault(), setCursor((c) => Math.max(0, (c ?? 1e9) - 1)));
      else if (e.key === "ArrowDown" || e.key === "j") (e.preventDefault(), setCursor((c) => (c == null ? null : c + 1)));
      else if (e.key === "End") setCursor(null);
      else if (e.key === "[") tune(-1);
      else if (e.key === "]") tune(1);
    };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  });
  if (!agents) return <div className="pe" />;
  const nEsc = esc ? esc.issues + esc.pulls : 0;
  const sorted = [...agents].sort((x, y) => ROLES.indexOf(x.role) - ROLES.indexOf(y.role));
  const showIndex = index || r.view === "agents" || r.view === "chats";
  return (
    <div className="pe">
      <nav className="pe-index">
        <button onClick={() => setIndex(!index)}>ferro {showIndex ? "−" : "+"}</button>
        {showIndex && (
          <div className="pe-lists">
            <p><b>Agents</b> {sorted.map((a, k) => <span key={a.name}>{k ? " · " : ""}<A to={`/agents/${a.name}`}>{a.name}</A></span>)}</p>
            <p><b>Conversations</b> {convs.map((c) => <span key={c.id}><A to={`/chat/${c.id}`}>{c.agent}: {c.title ?? "(nothing yet)"}</A>; </span>)}
              {agents.filter((a) => a.chatable).map((a) => <button key={a.name} onClick={() => send("/api/conversations", "POST", { agent: a.name }).then((c) => go(`/chat/${c.id}`))}>new with {a.name}</button>)}</p>
            <p><b>Earlier</b> {all.filter((x) => !live(x)).slice(0, 12).map((x, k) => <span key={x.id}>{k ? ", " : ""}<A to={`/runs/${x.id}`} className={`s-${x.state}`}>{x.id} {x.agent}</A></span>)}</p>
            <p><button onClick={() => fetch("/auth/logout", { method: "POST" }).then(() => alert("Signed out (prototype)."))}>sign out</button></p>
          </div>
        )}
      </nav>
      {r.view === "chat" ? <ChatView id={r.id} key={r.id} cursor={cursor} setCursor={setCursor} />
        : r.view === "agent" ? <AgentView name={r.id} now={now} refresh={reload} key={r.id} />
        : tuned ? <RunView id={tuned} now={now} key={tuned} cursor={cursor} setCursor={setCursor} />
        : <main className="pe-stage"><div className="pe-close"><p className="pe-line big">Quiet. No Run is going.</p></div></main>}
      <footer className="pe-dial">
        <span className="pe-hint">[ ] tune · ↑ ↓ step</span>
        {stations.map((s) => {
          const c = chatOf(s);
          return (
            <A key={s.id} to={c ? `/chat/${c.id}` : `/runs/${s.id}`} className={`pe-st ${s.id === tuned ? "on" : ""}`}>
              <Circled on={!!c} seed={s.id}>{s.agent} <small>{s.trigger ? item(s) : "chat"}</small></Circled>
              {s.id === tuned && <svg className="pe-under" viewBox="0 0 100 10" preserveAspectRatio="none" aria-hidden="true"><path d={stroke(s.id)} /></svg>}
            </A>
          );
        })}
        {agents.filter((a) => a.paused || !a.healthy).map((a) => <A key={a.name} to={`/agents/${a.name}`} className="pe-st off"><Circled seed={a.name.length + 3}>{a.name} <small>{a.paused ? "paused" : "broken"}</small></Circled></A>)}
        {nEsc > 0 && <a className="pe-st off" href="/gitea/issues?type=assigned&state=open"><Circled seed={11}>Gitea <small>{esc.issues} issues, {esc.pulls} pr for you</small></Circled></a>}
      </footer>
    </div>
  );
}
