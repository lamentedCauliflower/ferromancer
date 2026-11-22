// PROTOTYPE, throw away. Variant F = A + D, the two the Operator picked: D's night field with A's line across it as the only control.
// Typing on the line lights up whatever it names in the tree before you press Enter (`tomas`, `#431`, `hyttebok#14`, `failed`,
// `@maren`); the answer is written as sentences beside the tree. A Conversation opens as a Pi-style chat pane (PiChat.jsx) in the field.
import { useEffect, useRef, useState } from "react";
import { useJSON, useNow, send, prefetch, live, secs, dur, item, route, go, click } from "./data.js";
import { suggest } from "./VariantLine.jsx";
import { layout, Light, AgentNote, SX, SY } from "./VariantField.jsx";
import { PiChat, PiRun } from "./PiChat.jsx";
import "./linefield.css";

const A = ({ to, children, ...rest }) => <a href={to} onClick={click(to)} {...rest}>{children}</a>;
const address = (r) => ({ run: `#${r.id}`, agent: r.id, agents: "agents", chats: "conversations" })[r.view] ?? "";
const STATES = ["running", "starting", "succeeded", "failed", "timed_out", "cancelled", "interrupted"];

// Which lights the half-typed line is about.
function hinted(text, agents, runs) {
  const t = text.trim();
  if (!t) return new Set();
  let m;
  const out = new Set(agents.filter((a) => a.name.startsWith(t)).map((a) => a.name));
  if ((m = t.match(/^(?:cancel\s+)?#?(\d+)$/))) runs.filter((r) => String(r.id) === m[1]).forEach((r) => out.add(r.agent));
  if ((m = t.match(/^@(\S*)/))) agents.filter((a) => a.chatable && a.name.startsWith(m[1])).forEach((a) => out.add(a.name));
  if ((m = t.match(/^unpause\s+(\S*)$/))) agents.filter((a) => a.paused && a.name.startsWith(m[1])).forEach((a) => out.add(a.name));
  if ((m = t.match(/^([\w/-]+#\d+)$/))) runs.filter((r) => r.repo && `${r.repo}#${r.issue}`.endsWith(m[1])).forEach((r) => out.add(r.agent));
  if (t.length > 2) STATES.filter((s) => s.startsWith(t)).forEach((s) => runs.filter((r) => r.state === s).forEach((r) => out.add(r.agent)));
  return out;
}

// What the line takes, shown while it is focused and empty or unchanged, on "help" or "?", and when nothing matches.
const HELP = [["#431", "open a Task Run"], ["tomas", "open an Agent"], ["@maren hello", "start a Conversation"], ["cancel #431", "stop a live Task Run"],
  ["unpause tomas", "let a paused Agent work again"], ["failed", "Task Runs in a state"], ["hyttebok#14", "Task Runs on an issue"], ["agents", "all Agents (or task runs, conversations)"]];

function Line({ r, addr, agents, text: draft, setText }) {
  const text = draft ?? addr;
  const [sel, setSel] = useState(0);
  const [focus, setFocus] = useState(false);
  const ref = useRef();
  useEffect(() => {
    const on = (e) => { if (e.key === "/" && document.activeElement !== ref.current && !e.target.closest("textarea, input")) { e.preventDefault(); ref.current.focus(); ref.current.select(); } };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  }, []);
  const asked = ["help", "?"].includes(text.trim());
  const dirty = draft != null && text !== addr && !asked;
  const options = dirty ? suggest(text, agents) : [];
  const help = focus && (!dirty || !options.length);
  const key = (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, options.length - 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
    else if (e.key === "Escape") (setText(null), ref.current.blur());
    else if (e.key === "Tab" && !e.shiftKey && options.length) {
      // Tab completes the highlighted option (↑↓ picks another first); on a line that is already complete it moves down the list.
      e.preventDefault();
      const o = options[sel];
      if (o.fill && o.fill !== text) { setText(o.fill); setSel(0); } else setSel((sel + 1) % options.length);
    }
    else if (e.key === "Enter") {
      if (options[sel]) { options[sel].run(); ref.current.blur(); }
    }
  };
  return (
    <div className="pdl-wrap">
      <label className="pdl-line">
        <span className="pdl-prompt">ferro/</span>
        <input ref={ref} value={text} spellCheck={false} autoComplete="off" aria-label="Go to, or act"
          placeholder="#431  tomas  @maren"
          onFocus={() => setFocus(true)} onBlur={() => setFocus(false)}
          onChange={(e) => (setText(e.target.value), setSel(0))} onKeyDown={key} />
      </label>
      <div className="pdl-hint">/ to type · Tab completes · ↑↓ Enter · help lists what it takes</div>
      {focus && (dirty || help) && (
        <ol className="pdl-suggest">
          {options.map((o, i) => <li key={o.label} className={i === sel ? "on" : ""} onMouseEnter={() => setSel(i)} onMouseDown={(e) => (e.preventDefault(), o.run())}>{o.label}</li>)}
          {dirty && !options.length && <li className="none">Nothing in this Ferro answers to “{text}”. It takes:</li>}
          {help && HELP.map(([ex, what]) => <li key={ex} className="help" onMouseDown={(e) => (e.preventDefault(), setText(ex))}><span>{ex}</span> {what}</li>)}
        </ol>
      )}
    </div>
  );
}

// The home note, A's sentences in D's colours: who is working, then what needs you.
function Now({ agents, runs, asks, esc, now }) {
  const going = runs.filter(live), paused = agents.filter((a) => a.paused), sick = agents.filter((a) => !a.healthy);
  const nEsc = esc ? esc.issues + esc.pulls : 0;
  return (
    <div className="pdl-now">
      {going.length ? going.map((x) => <p key={x.id}><A to={`/agents/${x.agent}`}>{x.agent}</A> {x.trigger ? <>is {x.trigger === "review" ? "reviewing" : "on"} <A to={`/runs/${x.id}`}>{item(x)}</A></> : <A to={`/chat/${x.conversation}`}>is talking with you</A>}, {dur(secs(x, now))} in.</p>) : <p>No Task Run is going, and nobody is talking with you.</p>}
      {asks.map((q) => <p key={q.id} className="pd-clay"><A to={`/agents/${q.c.agent}`}>{q.c.agent}</A> asks you: <A to={`/chat/${q.c.id}`}>{q.title}</A></p>)}
      {paused.map((a) => <p key={a.name} className="pd-clay"><A to={`/agents/${a.name}`}>{a.name}</A> is out until {a.paused_until.slice(11, 16)} UTC, its cap spent. Type <kbd>unpause {a.name}</kbd>.</p>)}
      {sick.map((a) => <p key={a.name} className="pd-clay"><A to={`/agents/${a.name}`}>{a.name}</A> is broken: {a.reason}.</p>)}
      {!asks.length && !paused.length && !sick.length && !nEsc && <p>Nothing needs you.</p>}
    </div>
  );
}

// What a view needs before it can draw without a blank: F keeps the old view up until this is in (or 600ms pass).
function needs(path, search) {
  const r = route(path), q = new URLSearchParams(search);
  const f = ["agent", "state", "repo", "trigger"].filter((k) => q.get(k)).map((k) => [k, q.get(k)]);
  if (r.view === "run") return [prefetch(`/api/runs/${r.id}`)];
  if (r.view === "chat") return [prefetch(`/api/conversations/${r.id}`).then((c) => c?.run && prefetch(`/api/runs/${c.run}`))];
  if (r.view === "agent") return [prefetch(`/api/agents/${r.id}`).then((a) => a?.chatable && prefetch(`/api/agents/${r.id}/memory`))];
  return [f.length ? prefetch(`/api/runs?limit=60&${new URLSearchParams(f)}`) : null];
}
function useShown(key) {
  const [shown, setShown] = useState(key);
  useEffect(() => {
    if (key === shown) return;
    let done = false;
    const show = () => { if (!done) { done = true; setShown(key); } };
    const [p, s = ""] = key.split("?");
    Promise.all(needs(p, s)).then(show, show);
    const t = setTimeout(show, 600);
    return () => { done = true; clearTimeout(t); };
  }, [key]);
  return shown;
}

export default function VariantLineField({ path: wanted }) {
  const key = useShown(wanted + location.search);
  const [path, search = ""] = key.split("?");
  const r = route(path);
  const now = useNow();
  const { data: agents, reload } = useJSON("/api/agents");
  const q = new URLSearchParams(search);
  const filters = ["agent", "state", "repo", "trigger"].filter((k) => q.get(k)).map((k) => [k, q.get(k)]);
  const runs = useJSON("/api/runs?limit=60");
  const picked = useJSON(filters.length ? `/api/runs?limit=60&${new URLSearchParams(filters)}` : null).data?.runs ?? [];
  const convsData = useJSON("/api/conversations").data;
  const convs = convsData ?? [];
  const esc = useJSON("/api/escalations").data;
  const focusRun = useJSON(r.view === "run" ? `/api/runs/${r.id}` : null).data;
  const conv = useJSON(r.view === "chat" ? `/api/conversations/${r.id}` : null);
  const [text, setText] = useState(null); // null: the line shows the page's own address
  const [seenKey, setSeenKey] = useState(key);
  if (seenKey !== key) { setSeenKey(key); setText(null); } // in the same render as the new page, so no stale frame
  const [asks, setAsks] = useState([]);
  useEffect(() => { const t = setInterval(runs.reload, 5000); return () => clearInterval(t); }, []);
  // ponytail: per-Conversation fan-out; one pending-questions endpoint would replace it.
  useEffect(() => {
    Promise.all(convs.slice(0, 4).map((c) => fetch(`/api/conversations/${c.id}/questions`).then((x) => x.json()).then((qs) => qs.map((qq) => ({ ...qq, c })))))
      .then((xs) => setAsks(xs.flat()));
  }, [convsData, path]);
  if (!agents) return <div className="pd pdl" />;
  const all = runs.data?.runs ?? [];
  const work = all.filter((x) => x.trigger); // Task Runs only: a chat shows as its Conversation
  const { pos, kids, w, h } = layout(agents);
  const chatWith = r.view === "chat" ? conv.data?.agent : null;
  const on = r.view === "agent" ? r.id : focusRun?.agent ?? chatWith;
  const addr = r.view === "chat" ? (chatWith ? `@${chatWith}` : "") : address(r);
  const hint = hinted(text == null || text === addr ? "" : text, agents, all);
  const need = (a) => (!a.healthy ? "broken" : a.paused ? "paused" : asks.some((x) => x.c.agent === a.name) ? "asks you" : null);
  const nEsc = esc ? esc.issues + esc.pulls : 0;
  const lines = Object.entries(kids).flatMap(([p, cs]) => cs.map((c) => {
    const a = pos[p], b = pos[c];
    return <path key={c} className={hint.has(c) ? "hint" : ""} d={`M${a.x * SX},${a.y * SY + 8} V${a.y * SY + 34} H${b.x * SX} V${b.y * SY - 58}`} />;
  }));
  const qItem = q.get("q"), only = q.get("agent");
  const filtered = filters.length > 0 || !!qItem;
  const shown = (filters.length ? picked : work).filter((x) => x.trigger).filter((x) => !qItem || item(x) === qItem);
  const paned = r.view === "chat" || r.view === "run";
  const note = r.view === "run" ? null
    : r.view === "agent" ? <AgentNote name={r.id} now={now} refresh={reload} key={r.id} />
    : r.view === "chat" ? null
    : r.view === "chats" ? <><h2>conversations{only ? ` with ${only}` : ""}</h2><p className="pd-quiet">Type <kbd>@{agents.find((a) => a.chatable)?.name} and a message</kbd> to start one.</p>{convs.filter((c) => !only || c.agent === only).map((c) => <A key={c.id} to={`/chat/${c.id}`} className="pd-run conv"><span>{c.agent}</span><span>{c.title ?? "(nothing yet)"}</span></A>)}</>
    : r.view === "agents" ? <><h2>agents</h2>{agents.map((a) => <A key={a.name} to={`/agents/${a.name}`} className="pd-run agent"><span>{a.name}</span><span>{a.title}</span><span>{need(a) ?? (all.some((x) => x.agent === a.name && live(x)) ? "working" : "idle")}</span></A>)}</>
    : filtered ? <><h2>task runs where {[...filters.map(([k, v]) => `${k} is ${v.replace("_", " ")}`), qItem && `the item is ${qItem}`].filter(Boolean).join(" and ")}</h2>{!shown.length && <p className="pd-quiet">None in the last 60 Task Runs.</p>}{shown.map((x) => <A key={x.id} to={`/runs/${x.id}`} className={`pd-run s-${x.state}`}><span>{x.id}</span><span>{x.agent} · {item(x)}</span><span>{x.state.replace("_", " ")}</span><span>{dur(secs(x, now))}</span></A>)}</>
    : <Now agents={agents} runs={all} asks={asks} esc={esc} now={now} />;
  return (
    <div className={`pd pdl ${paned ? "chatting" : ""}`}>
      <header className="pd-top">
        <A to="/">ferro</A>
        <span>{new Date(now).toISOString().slice(11, 16)} UTC</span>
        <button onClick={() => fetch("/auth/logout", { method: "POST" }).then(() => alert("Signed out (prototype)."))}>sign out</button>
      </header>
      <Line r={r} addr={addr} agents={agents} text={text} setText={setText} />
      <div className={`pd-tree ${hint.size ? "hinting" : ""}`} style={{ width: (w - 1) * SX, height: h * SY, top: `max(260px, min(46vh, calc(100vh - ${h * SY + 170}px)))` }}>
        <svg className="pd-lines" style={{ width: w * SX + 40, height: h * SY + 40 }}>{lines}</svg>
        <span className={`pd-node op ${nEsc ? "need" : ""}`} style={{ left: pos["@op"].x * SX, top: 0 }}>
          <span className="pd-name">you</span>
          <span className="pd-dot" />
          {nEsc > 0 && <span className="pd-need"><a href="/gitea/issues?type=assigned&state=open">{esc.issues} issues</a> · <a href="/gitea/pulls?type=assigned&state=open">{esc.pulls} pr</a> in Gitea</span>}
        </span>
        {agents.map((a) => <Light key={a.name} a={a} p={pos[a.name]} runs={all} need={need(a)} on={on === a.name} hint={hint.has(a.name)} />)}
      </div>
      {note && <aside className="pd-note">{note}</aside>}
      {r.view === "chat" && <PiChat id={r.id} agents={agents} key={r.id} />}
      {r.view === "run" && <PiRun id={r.id} agents={agents} now={now} key={r.id} />}
      <footer className="pd-ticker">
        {work.filter((x) => !live(x)).slice(0, 6).map((x) => <A key={x.id} to={`/runs/${x.id}`} className={`s-${x.state}`}>{x.id} {x.agent} {x.state.replace("_", " ")}</A>)}
      </footer>
    </div>
  );
}
