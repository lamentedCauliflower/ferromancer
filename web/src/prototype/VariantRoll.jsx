// PROTOTYPE, throw away. Variant C, "Thermal roll": what a Ferro limits is money per UTC day, so the page is the till roll of that day.
// Every Run prints a receipt with its cost; the roll is torn at UTC midnight, when the caps reset; an Agent crossing its cap prints a
// red line (two-colour thermal paper: red is the Operator's ink); a Run whose transcript has been deleted has faded, as old thermal
// paper does. New paper comes out of the slot at the bottom, which is also where you type in a Conversation.
// Needs one API change: cost and tokens per Run in GET /api/runs (the mock adds them).
import { Fragment, useEffect, useRef, useState } from "react";
import { Markdown } from "@astryxdesign/core/Markdown";
import { useJSON, useStream, useNow, send, live, secs, dur, usd, item, ROLES, route, go, click } from "./data.js";
import "./roll.css";

const A = ({ to, children, className }) => <a href={to} onClick={click(to)} className={className}>{children}</a>;
const day = (t) => t.slice(0, 10);
const RETENTION_MS = 1 * 864e5; // ponytail: the mock's runRetentionDays; the real page would read it from the API.
const pad = (n) => String(n).padStart(4, "0");

function Line({ l, r }) {
  return <div className="pr-line"><span>{l}</span><span>{r}</span></div>;
}

function Items({ items }) {
  return (items ?? []).filter(Boolean).map((it, i) =>
    it.type === "message" ? <div key={i} className={`pr-it msg ${it.role}`}>{it.role === "user" ? <><b>PROMPT</b> {it.text}</> : <Markdown>{it.text}</Markdown>}</div>
    : it.type === "question" ? <div key={i} className="pr-it red">ASKED: {it.title}{it.answer ? ` — ${it.answer.value ?? (it.answer.cancelled ? "not answered" : it.answer.confirmed ? "yes" : "no")}` : ""}</div>
    : it.name === "memory" ? <div key={i} className="pr-it">MEMORY {it.is_error ? "NOT SAVED" : "SAVED"}: {it.result}</div>
    : <details key={i} className={`pr-it call ${it.is_error ? "err" : ""}`}><summary>{it.result == null ? "▸▸ " : it.is_error ? "✕ " : "· "}{it.args?.command ?? it.name}</summary>{it.result != null && <pre>{it.result}</pre>}</details>);
}

function Receipt({ r, now, open }) {
  const ref = useRef();
  const detail = useJSON(open ? `/api/runs/${r.id}` : null);
  const stream = useStream(live(r) ? r.id : null, detail.reload);
  useEffect(() => { const c = ref.current?.closest(".pr-paper"); if (open && c) c.scrollTop = ref.current.offsetTop - c.clientHeight / 3; }, [open]);
  const faded = r.ended_at && Date.parse(r.ended_at) < now - RETENTION_MS;
  const bad = ["failed", "timed_out", "interrupted"].includes(r.state);
  return (
    <div ref={ref} className={`pr-rcpt ${faded ? "faded" : ""} ${live(r) ? "printing" : ""} ${open ? "open" : ""}`} style={{ "--ink-d": 0.82 + ((r.id * 37) % 18) / 100 }}>
      <A to={open ? "/" : `/runs/${r.id}`} className="pr-head">
        <Line l={<b className="pr-no">#{pad(r.id)}</b>} r={<b>{r.agent.toUpperCase()}</b>} />
        <Line l={r.trigger ?? "chat"} r={r.repo ? `${r.repo}#${r.issue}` : ""} />
        <Line l={`${r.started_at.slice(11, 19)}Z${r.ended_at ? ` → ${r.ended_at.slice(11, 19)}Z` : ""}`} r={dur(secs(r, now))} />
        <Line l={r.tokens != null ? `${r.tokens.toLocaleString("en").replace(/,/g, " ")} tok` : "- tok"} r={<b>{usd(r.cost)}</b>} />
        {r.state !== "succeeded" && <Line l={<b className={bad ? "pr-red" : ""}>{live(r) ? "PRINTING…" : r.state.replace("_", " ").toUpperCase()}</b>} r={r.exit_reason && !live(r) ? r.exit_reason.replace("pi exited with ", "") : ""} />}
      </A>
      {live(r) && !open && <div className="pr-tail"><Items items={stream.slice(-4)} /></div>}
      {open && (
        <div className="pr-body">
          {detail.data?.transcript_expired && <p className="pr-it">TRANSCRIPT DELETED AFTER {detail.data.retention_days} DAY(S). THIS RECEIPT IS WHAT IS KEPT.</p>}
          <Items items={live(r) ? stream : detail.data?.transcript} />
          {r.item_url !== null && r.repo && <a className="pr-it" href={`/gitea/${r.repo}/issues/${r.issue}`}>OPEN {r.repo}#{r.issue} IN GITEA ↗</a>}
          {live(r) && <button className="pr-btn" onClick={() => confirm(`Cancel Run #${r.id}?`) && send(`/api/runs/${r.id}/cancel`, "POST")}>CANCEL #{r.id}</button>}
        </div>
      )}
      <div className="pr-dots" />
    </div>
  );
}

function Tear({ date, totals, caps }) {
  return (
    <div className="pr-tear">
      <div className="pr-tear-body">
        <Line l={<b>UTC {date} CLOSED</b>} r="" />
        {Object.entries(totals).map(([a, x]) => <Line key={a} l={a} r={`${usd(x)}${caps[a] != null ? ` / ${usd(caps[a])}` : ""}`} />)}
        <Line l="caps reset" r="00:00Z" />
      </div>
      <div className="pr-tear-edge" />
      <div className="pr-tear-edge down" />
    </div>
  );
}

function Roll({ runs, agents, now, openId, only }) {
  const caps = Object.fromEntries(agents.map((a) => [a.name, a.limits?.daily_cost_cap ?? a.cap ?? null]));
  const asc = [...runs].reverse();
  const out = [];
  let spent = {}, crossed = {}, hidden = 0;
  asc.forEach((r, i) => {
    const prev = asc[i - 1];
    if (prev && day(prev.started_at) !== day(r.started_at)) {
      out.push(<Tear key={`t${r.id}`} date={day(prev.started_at)} totals={spent} caps={caps} />);
      spent = {}; crossed = {};
    }
    spent[r.agent] = (spent[r.agent] ?? 0) + (r.cost ?? 0);
    if (only && r.agent !== only) { hidden++; return; }
    if (hidden) { out.push(<div key={`h${r.id}`} className="pr-skip">· · · {hidden} by others · · ·</div>); hidden = 0; }
    out.push(<Receipt key={r.id} r={r} now={now} open={String(r.id) === openId} />);
    if (caps[r.agent] != null && !crossed[r.agent] && spent[r.agent] > caps[r.agent]) {
      crossed[r.agent] = true;
      const a = agents.find((x) => x.name === r.agent);
      out.push(
        <div key={`c${r.id}`} className="pr-stamp">
          {r.agent.toUpperCase()} OVER ITS CAP: {usd(spent[r.agent])} / {usd(caps[r.agent])}
          <br />{a?.paused && day(r.started_at) === day(new Date(now).toISOString()) ? <>PAUSED TILL 00:00Z <button className="pr-btn red" onClick={() => confirm(`Unpause ${a.name}? It may spend up to its cap again.`) && send(`/api/agents/${a.name}/unpause`, "POST").then(() => go(location.pathname))}>UNPAUSE {a.name.toUpperCase()}</button></> : "PAUSED TILL 00:00Z"}
        </div>,
      );
    }
  });
  if (hidden) out.push(<div key="hend" className="pr-skip">· · · {hidden} by others · · ·</div>);
  return out;
}

function ChatRoll({ id, c }) {
  const stream = useStream(c?.run);
  const all = [...(c?.history ?? []), ...stream].filter(Boolean);
  const end = useRef();
  useEffect(() => { const c = end.current?.closest(".pr-paper"); if (c) c.scrollTop = c.scrollHeight; }, [all.length]);
  const answer = (q, body) => send(`/api/conversations/${id}/questions/${encodeURIComponent(q.id)}/answer`, "POST", body);
  return (
    <div className="pr-rcpt chat">
      <Line l={<b className="pr-no">CONVERSATION #{id}</b>} r={<b>{c?.agent.toUpperCase()}</b>} />
      <Line l={c?.created_at.slice(0, 16).replace("T", " ") + "Z"} r="" />
      <div className="pr-dots" />
      {all.map((it, i) => it.type === "question" && !it.answer ? (
        <div key={i} className="pr-stamp">
          {it.title}
          <div>{it.kind === "choice" && it.options.map((o) => <button key={o} className="pr-btn red" onClick={() => answer(it, { value: o })}>{o}</button>)}
            {it.kind === "confirm" && <><button className="pr-btn red" onClick={() => answer(it, { confirmed: true })}>YES</button><button className="pr-btn red" onClick={() => answer(it, { confirmed: false })}>NO</button></>}
            <button className="pr-btn" onClick={() => answer(it, { cancelled: true })}>NO ANSWER</button></div>
        </div>
      ) : it.type === "message" && it.role === "user" ? <div key={i} className="pr-it op"><b>OP &gt;</b> {it.text}</div> : <Items key={i} items={[it]} />)}
      <span ref={end} />
    </div>
  );
}

// The machine's face: the day's money in poster type, the Agents' lines under it, and what needs the Operator in red.
function Face({ r, agents, runs, now, reload }) {
  const esc = useJSON("/api/escalations").data;
  const convs = useJSON("/api/conversations").data ?? [];
  const agent = useJSON(r.view === "agent" ? `/api/agents/${r.id}` : null);
  const mem = useJSON(agent.data?.chatable ? `/api/agents/${r.id}/memory` : null);
  const [text, setText] = useState(null);
  const today = day(new Date(now).toISOString());
  const todays = runs.filter((x) => day(x.started_at) === today);
  const total = todays.reduce((s, x) => s + (x.cost ?? 0), 0);
  const by = (n) => todays.filter((x) => x.agent === n).reduce((s, x) => s + (x.cost ?? 0), 0);
  const sorted = [...agents].sort((x, y) => ROLES.indexOf(x.role) - ROLES.indexOf(y.role));
  return (
    <aside className="pr-face">
      <nav className="pr-nav"><A to="/">ROLL</A><A to="/agents">AGENTS</A><A to="/chat">CHAT</A><button onClick={() => fetch("/auth/logout", { method: "POST" }).then(() => alert("Signed out (prototype)."))}>SIGN OUT</button></nav>
      <div className="pr-total"><small>UTC {today}</small>{usd(total).replace(/(\.\d\d)\d\d$/, "$1")}</div>
      <div className="pr-agents">
        {sorted.map((a) => (
          <A key={a.name} to={`/agents/${a.name}`} className={`pr-ag ${a.paused || !a.healthy ? "red" : ""} ${r.id === a.name ? "on" : ""}`}>
            <span>{a.name}</span><span>{a.title}</span><span>{usd(by(a.name))}</span>
            <span>{a.paused ? "paused" : !a.healthy ? "unhealthy" : runs.some((x) => x.agent === a.name && live(x)) ? "printing" : ""}</span>
          </A>
        ))}
      </div>
      {esc && esc.issues + esc.pulls > 0 && <p className="pr-red-face">Gitea: <a href="/gitea/issues?type=assigned&state=open">{esc.issues} issues</a> and <a href="/gitea/pulls?type=assigned&state=open">{esc.pulls} PR</a> assigned to you</p>}
      {agents.filter((a) => !a.healthy).map((a) => <p key={a.name} className="pr-red-face">{a.name}: {a.reason}</p>)}
      {agent.data && (
        <div className="pr-agent">
          <h2>{agent.data.name}</h2>
          <p className="pr-dim">{agent.data.title} · {agent.data.role}</p>
          <p>{agent.data.description}</p>
          <p className="pr-dim">{agent.data.model} · reports to {agent.data.reports_to ?? "the Operator"} · timeout {dur(agent.data.limits.run_timeout)} · {agent.data.limits.max_concurrent_runs ?? "Ferro's"} at once · cap {usd(agent.data.limits.daily_cost_cap)} · counted toward it {usd(agent.data.cap_spent)}</p>
          {agent.data.chatable && <button className="pr-fbtn" onClick={() => send("/api/conversations", "POST", { agent: r.id }).then((c) => go(`/chat/${c.id}`))}>New Conversation with {r.id}</button>}
          {mem.data && (() => {
            const v = text ?? mem.data.content, size = new TextEncoder().encode(v).length;
            return <>
              <h3>Chat Memory · {mem.data.last_change?.conversation ? <A to={`/chat/${mem.data.last_change.conversation}`}>from #{mem.data.last_change.conversation}</A> : mem.data.last_change ? "by you" : "empty"}</h3>
              <textarea rows={7} value={v} onChange={(e) => setText(e.target.value)} />
              <p className="pr-dim">{size} / {mem.data.max_bytes} bytes <button className="pr-fbtn" disabled={size > mem.data.max_bytes || text == null} onClick={() => send(`/api/agents/${r.id}/memory`, "PUT", { content: v }).then(() => (setText(null), mem.reload()))}>Save</button></p>
            </>;
          })()}
        </div>
      )}
      {(r.view === "chats" || r.view === "chat") && (
        <div className="pr-agent">
          <h3>Conversations</h3>
          {convs.map((c) => <A key={c.id} to={`/chat/${c.id}`} className={`pr-conv ${r.id === String(c.id) ? "on" : ""}`}><span>{c.agent}</span><span>{c.title ?? "(nothing yet)"}</span></A>)}
          <p>{agents.filter((a) => a.chatable).map((a) => <button key={a.name} className="pr-fbtn" onClick={() => send("/api/conversations", "POST", { agent: a.name }).then((c) => go(`/chat/${c.id}`))}>New with {a.name}</button>)}</p>
        </div>
      )}
    </aside>
  );
}

export default function VariantRoll({ path }) {
  const r = route(path);
  const now = useNow();
  const { data: agents, reload } = useJSON("/api/agents");
  const runs = useJSON("/api/runs?limit=80");
  const [details, setDetails] = useState({});
  const [msg, setMsg] = useState("");
  const conv = useJSON(r.view === "chat" ? `/api/conversations/${r.id}` : null);
  useEffect(() => { const t = setInterval(runs.reload, 5000); return () => clearInterval(t); }, []);
  // Caps live on each Agent's detail; fetched once per Agent.
  useEffect(() => { agents?.forEach((a) => fetch(`/api/agents/${a.name}`).then((x) => x.json()).then((d) => setDetails((s) => ({ ...s, [a.name]: d })))); }, [agents]);
  const first = useRef(true), paper = useRef();
  useEffect(() => { if (runs.data && first.current && r.view !== "run") { first.current = false; paper.current && (paper.current.scrollTop = paper.current.scrollHeight); } }, [runs.data]);
  if (!agents || !runs.data) return <div className="pr" />;
  const merged = agents.map((a) => ({ ...a, ...details[a.name] }));
  const going = runs.data.runs.filter(live);
  const say = () => msg.trim() && send(`/api/conversations/${r.id}/messages`, "POST", { text: msg }).then(() => (setMsg(""), conv.reload()));
  return (
    <div className="pr">
      <main className="pr-paper" ref={paper}>
        <div className="pr-roll-top">ROLL CONTINUES ABOVE · {runs.data.next ? "OLDER RUNS NOT LOADED" : "START OF RECORDS"}</div>
        {r.view === "chat" ? <ChatRoll id={r.id} c={conv.data} key={r.id} /> : <Roll runs={runs.data.runs} agents={merged} now={now} openId={r.view === "run" ? r.id : null} only={r.view === "agent" ? r.id : null} />}
      </main>
      <Face r={r} agents={merged} runs={runs.data.runs} now={now} reload={reload} />
      <footer className="pr-slot">
        <div className="pr-slit" />
        {r.view === "chat" ? (
          <form className="pr-say" onSubmit={(e) => (e.preventDefault(), say())}>
            <span>TO {conv.data?.agent?.toUpperCase()} &gt;</span>
            <input value={msg} onChange={(e) => setMsg(e.target.value)} placeholder="type and press Enter" aria-label="Message" />
          </form>
        ) : (
          <p className="pr-status">{going.length ? `PRINTING ${going.map((x) => `#${x.id} ${x.agent}`).join(" · ")}` : "IDLE · NOTHING PRINTING"}</p>
        )}
      </footer>
    </div>
  );
}
