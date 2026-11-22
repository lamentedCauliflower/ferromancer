// PROTOTYPE, throw away. Variant B, "Folds": the Agents are strangers sharing one Ferro, so the page is the row of them, in Role order,
// with the Operator last (an Escalation is an assignment to them). Each Agent is a sheet of paper: shut while it has no Run, unfolded
// while it works, and with a corner turned down when it needs the Operator: the sheet's back is orange, so a fold shows it.
import { useEffect, useRef, useState } from "react";
import { Markdown } from "@astryxdesign/core/Markdown";
import { useJSON, useStream, useNow, send, live, secs, dur, usd, item, ROLES, route, go, click } from "./data.js";
import "./folds.css";

const A = ({ to, children, ...rest }) => <a href={to} onClick={click(to)} {...rest}>{children}</a>;

// The giant name is cut out of the Agent's own commands: the letters are a stencil over what it typed.
function nameArt(lines) {
  const text = (lines.length ? lines : ["idle"]).join("   ").replace(/[<&"]/g, " ");
  const rows = Array.from({ length: 32 }, (_, i) => `<text x="${-(i * 37) % 300}" y="${6 + i * 5.6}">${text} ${text}</text>`).join("");
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="700" height="180" font-family="monospace" font-size="7" font-weight="bold" fill="#111">${rows}</svg>`;
  return { backgroundImage: `url("data:image/svg+xml,${encodeURIComponent(svg)}")` };
}

function Tail({ items }) {
  const ref = useRef();
  useEffect(() => { ref.current && (ref.current.scrollTop = ref.current.scrollHeight); }, [items.length]);
  return (
    <div className="pf-tail" ref={ref}>
      {items.filter(Boolean).map((it, i) =>
        it.type === "message" ? <p key={i} className={it.role}>{it.text}</p>
        : it.type === "question" ? <p key={i} className="ask">asks: {it.title}</p>
        : <p key={i} className={`call ${it.is_error ? "err" : ""} ${it.result == null ? "busy" : ""}`}>$ {it.args?.command ?? it.name}</p>)}
    </div>
  );
}

function Pleats({ runs, now }) {
  return <div className="pf-pleats">{runs.map((r) => <A key={r.id} to={`/runs/${r.id}`} className={`pf-pleat s-${r.state}`}><span>#{r.id}</span><span>{item(r)}</span><span>{r.state.replace("_", " ")}</span><span>{dur(secs(r, now))}</span></A>)}</div>;
}

function LiveRun({ r, now, compact }) {
  const items = useStream(r.id);
  return (
    <div className="pf-live">
      <p className="pf-on">{r.trigger ? <>{r.trigger === "review" ? "reviewing" : r.trigger === "rework" ? "reworking" : "on"} <A to={`/runs/${r.id}`}>{item(r)}</A></> : <A to={`/runs/${r.id}`}>in a Chat Run</A>} · {dur(secs(r, now))}{r.state === "starting" && " · starting"}</p>
      {!compact && <Tail items={items} />}
      <button className="pf-btn" onClick={() => confirm(`Cancel Run #${r.id}? It cannot be resumed.`) && send(`/api/runs/${r.id}/cancel`, "POST")}>Cancel #{r.id}</button>
    </div>
  );
}

function Step({ it }) {
  const [open, setOpen] = useState(false);
  if (it.type === "message") return <div className={`pf-msg ${it.role}`}>{it.role === "user" ? it.text : <Markdown>{it.text}</Markdown>}</div>;
  if (it.type === "question") return null;
  if (it.name === "memory") return <div className="pf-msg note">Chat Memory {it.is_error ? "not saved" : "updated"}: {it.result}</div>;
  return (
    <div className={`pf-call ${it.is_error ? "err" : ""}`} onClick={() => setOpen(!open)}>
      <code>$ {it.args?.command ?? JSON.stringify(it.args)}{it.result == null && "  …"}</code>
      {open && it.result != null && <pre>{it.result}</pre>}
    </div>
  );
}

function RunSheet({ id, now }) {
  const { data: run, reload } = useJSON(`/api/runs/${id}`);
  const stream = useStream(run && live(run) ? run.id : null, reload);
  if (!run) return null;
  return (
    <div className="pf-sheet">
      <h3>Run #{run.id} · {run.state.replace("_", " ")}</h3>
      <p className="pf-small">{run.trigger ? <><a href={run.item_url}>{run.repo}#{run.issue}</a> · {run.trigger}</> : "Chat Run"} · {dur(secs(run, now))} · {run.tokens ?? "-"} tokens · {usd(run.cost)}{run.exit_reason && ` · ${run.exit_reason}`}</p>
      {run.transcript_expired && <p className="pf-small">Transcript removed after {run.retention_days} day(s).</p>}
      {(live(run) ? stream : run.transcript ?? []).filter(Boolean).map((it, i) => <Step key={i} it={it} />)}
    </div>
  );
}

function Question({ q, conv }) {
  const [v, setV] = useState("");
  const answer = (body) => send(`/api/conversations/${conv}/questions/${encodeURIComponent(q.id)}/answer`, "POST", body);
  if (q.answer) return <div className="pf-msg note">{q.title}: {q.answer.value ?? (q.answer.cancelled ? "not answered" : q.answer.confirmed ? "yes" : "no")}</div>;
  return (
    <div className="pf-ask">
      <p>{q.title}</p>
      {q.kind === "choice" && q.options.map((o) => <button key={o} className="pf-btn" onClick={() => answer({ value: o })}>{o}</button>)}
      {q.kind === "confirm" && <><button className="pf-btn" onClick={() => answer({ confirmed: true })}>Yes</button><button className="pf-btn" onClick={() => answer({ confirmed: false })}>No</button></>}
      {q.kind === "text" && <><input value={v} onChange={(e) => setV(e.target.value)} /><button className="pf-btn" onClick={() => answer({ value: v })}>Answer</button></>}
      <button className="pf-btn quiet" onClick={() => answer({ cancelled: true })}>Cancel</button>
    </div>
  );
}

function ChatSheet({ id }) {
  const { data: c } = useJSON(`/api/conversations/${id}`);
  const [run, setRun] = useState(null);
  const stream = useStream(run ?? c?.run);
  const [text, setText] = useState("");
  const end = useRef();
  const all = [...(c?.history ?? []), ...stream].filter(Boolean);
  useEffect(() => { const f = end.current?.closest(".pf-face"); if (f) f.scrollTop = f.scrollHeight; }, [all.length]);
  const say = () => text.trim() && send(`/api/conversations/${id}/messages`, "POST", { text }).then((m) => (setRun(m.run), setText("")));
  return (
    <div className="pf-sheet chat">
      <h3>Conversation #{id}</h3>
      <div className="pf-thread">{all.map((it, i) => (it.type === "question" ? <Question key={i} q={it} conv={id} /> : <Step key={i} it={it} />))}<span ref={end} /></div>
      <div className="pf-compose">
        <textarea rows={2} value={text} placeholder="Write to the Agent" onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && !e.shiftKey && (e.preventDefault(), say())} />
        <button className="pf-btn" onClick={say}>Send</button>
      </div>
    </div>
  );
}

function AgentSheet({ name, now, onChange }) {
  const { data: a, reload } = useJSON(`/api/agents/${name}`);
  const mem = useJSON(a?.chatable ? `/api/agents/${name}/memory` : null);
  const convs = (useJSON(a?.chatable ? "/api/conversations" : null).data ?? []).filter((c) => c.agent === name);
  const [text, setText] = useState(null);
  if (!a) return null;
  const cap = a.limits.daily_cost_cap;
  const m = mem.data, value = text ?? m?.content ?? "", size = new TextEncoder().encode(value).length;
  return (
    <div className="pf-sheet">
      <p className="pf-desc">{a.description}</p>
      <dl className="pf-dl">
        <dt>reports to</dt><dd>{a.reports_to ? <A to={`/agents/${a.reports_to}`}>{a.reports_to}</A> : "the Operator"}</dd>
        <dt>model</dt><dd>{a.model}</dd>
        <dt>today</dt><dd>{usd(a.spent_today)}{cap != null ? ` of ${usd(cap)}` : ", no cap"}</dd>
        <dt>timeout</dt><dd>{dur(a.limits.run_timeout)}</dd>
        <dt>at once</dt><dd>{a.limits.max_concurrent_runs ?? "Ferro's cap"}</dd>
        <dt>unpaused</dt><dd>{a.last_unpause ? `${a.last_unpause.by} ${a.last_unpause.at.slice(0, 16).replace("T", " ")}` : "never"}</dd>
      </dl>
      {a.chatable && (
        <>
          <h3>Conversations <button className="pf-btn" onClick={() => send("/api/conversations", "POST", { agent: name }).then((c) => go(`/chat/${c.id}`))}>Talk to {name}</button></h3>
          {convs.map((c) => <A key={c.id} to={`/chat/${c.id}`} className="pf-pleat conv"><span>#{c.id}</span><span>{c.title ?? "(nothing yet)"}</span></A>)}
          <h3>Chat Memory</h3>
          {m && <>
            <p className="pf-small">{m.last_change ? (m.last_change.conversation ? <>Last written in <A to={`/chat/${m.last_change.conversation}`}>Conversation #{m.last_change.conversation}</A></> : "Last written by you") : "Never written"}</p>
            <textarea className="pf-memory" rows={8} value={value} onChange={(e) => setText(e.target.value)} />
            <p className="pf-small">{size} / {m.max_bytes} bytes <button className="pf-btn" disabled={size > m.max_bytes || text == null} onClick={() => send(`/api/agents/${name}/memory`, "PUT", { content: value }).then(() => (setText(null), mem.reload()))}>Save</button></p>
          </>}
        </>
      )}
      <h3>Runs · <A to={`/agents/${name}`}>{name}</A></h3>
      <Pleats runs={a.runs} now={now} />
    </div>
  );
}

// One Agent's sheet. `fold` is shut, half (a corner down: it needs you), open (working) or wide (the one you opened).
function Panel({ a, fold, liveRuns, recent, now, body, asks, reload }) {
  const words = recent.map((r) => `${item(r)} ${r.state}`).concat(liveRuns.map((r) => item(r)));
  const needs = a.paused || !a.healthy || asks.length > 0;
  return (
    <section className={`pf-panel ${fold} ${needs ? "dog" : ""}`} aria-label={a.name}>
      <A to={`/agents/${a.name}`} className="pf-spine">
        <span className="pf-vname">{a.name}</span>
        <span className="pf-vrole">{a.title}</span>
      </A>
      {fold !== "shut" && (
        <div className="pf-face">
          <A to={`/agents/${a.name}`} className="pf-name" style={nameArt(words)}>{a.name}</A>
          <p className="pf-small">{a.title} · {a.role} · {a.model}</p>
          {needs && (
            <div className="pf-back">
              {a.paused && <p>Paused until {a.paused_until.slice(11, 16)} UTC: today's cap is spent. <button className="pf-btn ink" onClick={() => confirm(`Unpause ${a.name}? It may spend up to its cap again.`) && send(`/api/agents/${a.name}/unpause`, "POST").then(reload)}>Unpause</button></p>}
              {!a.healthy && <p>Unhealthy: {a.reason}</p>}
              {asks.map((q) => <p key={q.id}>Asks you: <A to={`/chat/${q.c.id}`}>{q.title}</A></p>)}
            </div>
          )}
          {liveRuns.map((r) => <LiveRun key={r.id} r={r} now={now} compact={fold === "half"} />)}
          {body}
          {fold === "open" && !body && <Pleats runs={recent.slice(0, 6)} now={now} />}
        </div>
      )}
    </section>
  );
}

function OperatorPanel({ fold, convs }) {
  const me = useJSON("/api/me").data;
  const esc = useJSON("/api/escalations").data;
  const n = esc ? esc.issues + esc.pulls : 0;
  return (
    <section className={`pf-panel op ${fold} ${n ? "dog" : ""}`} aria-label="Operator">
      <A to="/chat" className="pf-spine"><span className="pf-vname">{me?.login ?? "you"}</span><span className="pf-vrole">operator</span></A>
      {fold !== "shut" && (
        <div className="pf-face">
          <span className="pf-name plain">{me?.login ?? "you"}</span>
          <p className="pf-small">the Operator · Escalations land here</p>
          {n > 0 && <div className="pf-back"><p>Assigned to you in Gitea: <a href="/gitea/issues?type=assigned&state=open">{esc.issues} issues</a>, <a href="/gitea/pulls?type=assigned&state=open">{esc.pulls} pull request{esc.pulls === 1 ? "" : "s"}</a></p></div>}
          <h3>Conversations</h3>
          {convs.map((c) => <A key={c.id} to={`/chat/${c.id}`} className="pf-pleat conv"><span>{c.agent}</span><span>{c.title ?? "(nothing yet)"}</span></A>)}
          <p><button className="pf-btn quiet" onClick={() => fetch("/auth/logout", { method: "POST" }).then(() => alert("Signed out (prototype)."))}>Sign out</button></p>
        </div>
      )}
    </section>
  );
}

export default function VariantFolds({ path }) {
  const r = route(path);
  const now = useNow();
  const { data: agents, reload } = useJSON("/api/agents");
  const runs = useJSON("/api/runs?limit=80");
  const convs = useJSON("/api/conversations").data ?? [];
  const runOf = useJSON(r.view === "run" ? `/api/runs/${r.id}` : null).data;
  const chatOf = useJSON(r.view === "chat" ? `/api/conversations/${r.id}` : null).data;
  const [asks, setAsks] = useState([]);
  useEffect(() => { const t = setInterval(runs.reload, 5000); return () => clearInterval(t); }, []);
  // ponytail: one request per recent Conversation; a single pending-questions endpoint would do.
  useEffect(() => {
    Promise.all(convs.slice(0, 4).map((c) => fetch(`/api/conversations/${c.id}/questions`).then((x) => x.json()).then((qs) => qs.map((q) => ({ ...q, c })))))
      .then((xs) => setAsks(xs.flat()));
  }, [convs.length, path]);
  if (!agents) return <div className="pf" />;
  const all = runs.data?.runs ?? [];
  const focus = r.view === "agent" ? r.id : r.view === "run" ? runOf?.agent : r.view === "chat" ? chatOf?.agent : null;
  const sorted = [...agents].sort((x, y) => ROLES.indexOf(x.role) - ROLES.indexOf(y.role));
  const reloadAll = () => (reload(), runs.reload());
  return (
    <div className="pf">
      {sorted.map((a) => {
        const liveRuns = all.filter((x) => x.agent === a.name && live(x));
        const mine = asks.filter((q) => q.c.agent === a.name);
        const needs = a.paused || !a.healthy || mine.length > 0;
        const fold = focus === a.name ? "wide"
          : focus ? (liveRuns.length || needs ? "half" : "shut")
          : r.view === "agents" ? "half"
          : r.view === "chats" ? (a.chatable ? "open" : "shut")
          : liveRuns.length ? "open" : needs ? "half" : "shut";
        const body = focus === a.name ? (r.view === "run" ? <RunSheet id={r.id} now={now} key={r.id} /> : r.view === "chat" ? <ChatSheet id={r.id} key={r.id} /> : <AgentSheet name={a.name} now={now} onChange={reloadAll} key={a.name} />)
          : r.view === "chats" && a.chatable ? <AgentSheet name={a.name} now={now} onChange={reloadAll} /> : null;
        return <Panel key={a.name} a={a} fold={fold} liveRuns={focus === a.name && r.view !== "agent" ? [] : liveRuns} recent={all.filter((x) => x.agent === a.name && !live(x))} now={now} body={body} asks={mine} reload={reloadAll} />;
      })}
      <OperatorPanel fold={focus ? "shut" : "half"} convs={convs} />
    </div>
  );
}
