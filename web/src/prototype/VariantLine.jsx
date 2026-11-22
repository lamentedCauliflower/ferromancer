// PROTOTYPE, throw away. Variant A, "One line": every Ferro thing already has a short name (#412, tomas, hyttebok#14, @maren), so the
// whole UI is one address line across the screen. Type a name to go there, `@agent text` to start a Conversation, `unpause tomas` or
// `cancel #412` to act. Inside a Conversation the same line is the composer. Below it, the answer, in sentences.
import { useEffect, useRef, useState } from "react";
import { Markdown } from "@astryxdesign/core/Markdown";
import { useJSON, useStream, useNow, send, sure, live, secs, dur, usd, hhmm, item, ROLES, route, go, click } from "./data.js";
import "./line.css";

const A = ({ to, children, className }) => <a href={to} onClick={click(to)} className={className}>{children}</a>;
const STATES = ["running", "starting", "succeeded", "failed", "timed_out", "cancelled", "interrupted"];

// Each option carries `fill`: what Tab completes the line to (F's line).
export function suggest(text, agents) {
  const t = text.trim(), out = [];
  if (!t) return out;
  const run = t.match(/^#?(\d+)$/)?.[1];
  if (run) out.push({ label: `Task Run #${run}`, fill: `#${run}`, run: () => go(`/runs/${run}`) });
  const cancel = t.match(/^cancel\s+#?(\d+)$/)?.[1];
  if (cancel) out.push({ label: `Cancel Task Run #${cancel}`, fill: `cancel #${cancel}`, run: () => sure.cancel(cancel) && send(`/api/runs/${cancel}/cancel`, "POST").then(() => go(`/runs/${cancel}`)) });
  // `unp` already means unpause: Tab completes the word and the name.
  const unpause = t.match(/^unpause\s+(\S*)$/)?.[1] ?? (t.length > 1 && "unpause".startsWith(t) ? "" : null);
  if (unpause != null) agents.filter((a) => a.paused && a.name.startsWith(unpause)).forEach((a) => out.push({ label: `Unpause ${a.name}`, fill: `unpause ${a.name}`, hot: true, run: () => sure.unpause(a.name) && send(`/api/agents/${a.name}/unpause`, "POST").then(() => go(`/agents/${a.name}`)) }));
  const at = t.match(/^@(\S*)\s*(.*)$/);
  if (at) {
    const [, who, said] = at;
    agents.filter((a) => a.chatable && a.name.startsWith(who)).forEach((a) =>
      out.push(said
        ? { label: `Say to ${a.name}: “${said}”`, fill: `@${a.name} ${said}`, run: () => send("/api/conversations", "POST", { agent: a.name }).then((c) => send(`/api/conversations/${c.id}/messages`, "POST", { text: said }).then(() => go(`/chat/${c.id}`))) }
        : { label: `Conversations with ${a.name}`, fill: `@${a.name} `, run: () => go(`/chat?agent=${a.name}`) }));
  }
  const on = t.match(/^([\w/-]+)#(\d+)$/);
  if (on) { const it = `${on[1].split("/").pop()}#${on[2]}`; out.push({ label: `Task Runs on ${it}`, fill: it, run: () => go(`/?q=${encodeURIComponent(it)}`) }); }
  agents.filter((a) => a.name.startsWith(t)).forEach((a) => out.push({ label: `${a.name}, ${a.title} (${a.role})${a.paused ? ", paused" : ""}${a.healthy ? "" : ", unhealthy"}`, fill: a.name, run: () => go(`/agents/${a.name}`) }));
  STATES.filter((s) => s.startsWith(t)).forEach((s) => out.push({ label: `${s.replace("_", " ")} Task Runs`, fill: s, run: () => go(`/?state=${s}`) }));
  const lists = [["task runs", "All Task Runs", "/"], ["runs", "All Task Runs", "/"], ["agents", "All Agents", "/agents"], ["conversations", "All Conversations", "/chat"], ["chats", "All Conversations", "/chat"]];
  lists.forEach(([w, label, to]) => w.startsWith(t) && !out.some((o) => o.label === label) && out.push({ label, fill: w, run: () => go(to) }));
  return out;
}

const address = (r) => ({ run: `#${r.id}`, agent: r.id, agents: "agents", chats: "chats" })[r.view] ?? "";

function Line({ r, agents, onSay, chatWith }) {
  const [text, setText] = useState(address(r));
  const [sel, setSel] = useState(0);
  const ref = useRef();
  useEffect(() => { setText(chatWith ? "" : address(r)); }, [r.view, r.id, chatWith]);
  useEffect(() => {
    const on = (e) => { if (e.key === "/" && document.activeElement !== ref.current && !e.target.closest("textarea, input")) { e.preventDefault(); ref.current.focus(); ref.current.select(); } };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  }, []);
  const dirty = !chatWith && text !== address(r);
  const options = dirty ? suggest(text, agents) : [];
  const key = (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); setSel((s) => Math.min(s + 1, options.length - 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setSel((s) => Math.max(s - 1, 0)); }
    else if (e.key === "Escape") chatWith ? go("/chat") : (setText(address(r)), ref.current.blur());
    else if (e.key === "Enter") {
      if (chatWith) { if (text.trim()) { onSay(text); setText(""); } }
      else if (options[sel]) { options[sel].run(); ref.current.blur(); }
    }
  };
  return (
    <div className="pl-linewrap">
      <label className="pl-line">
        <span className="pl-prompt">{chatWith ? `@${chatWith} ›` : "ferro/"}</span>
        <input ref={ref} value={text} spellCheck={false} autoComplete="off" aria-label={chatWith ? `Message to ${chatWith}` : "Go to, or act"}
          placeholder={chatWith ? "say something" : "#412  tomas  hyttebok#14  @maren …"}
          onChange={(e) => (setText(e.target.value), setSel(0))} onKeyDown={key} />
      </label>
      <div className="pl-hint">{chatWith ? "Enter sends · Esc leaves the Conversation" : "/ to type · ↑↓ Enter · try “unpause tomas” or “@maren hello”"}</div>
      {dirty && (
        <ol className="pl-suggest">
          {options.length ? options.map((o, i) => <li key={o.label} className={i === sel ? "on" : ""} onMouseEnter={() => setSel(i)} onMouseDown={(e) => (e.preventDefault(), o.run())}>{o.label}</li>) : <li className="none">Nothing in this Ferro answers to “{text}”.</li>}
        </ol>
      )}
    </div>
  );
}

function RunRow({ r, now }) {
  return (
    <A to={`/runs/${r.id}`} className={`pl-row s-${r.state}`}>
      <span>#{r.id}</span><span>{hhmm(Date.parse(r.started_at))}</span><span>{r.agent}</span><span>{r.trigger ?? "chat"}</span><span>{item(r)}</span><span className="st">{r.state.replace("_", " ")}</span><span>{dur(secs(r, now))}</span>
    </A>
  );
}

function Now({ agents, runs, now }) {
  const esc = useJSON("/api/escalations").data;
  const convs = useJSON("/api/conversations").data ?? [];
  const [asks, setAsks] = useState([]);
  // ponytail: a pending-questions-across-Conversations endpoint would replace this per-Conversation fan-out.
  useEffect(() => {
    Promise.all(convs.slice(0, 4).map((c) => fetch(`/api/conversations/${c.id}/questions`).then((r) => r.json()).then((qs) => qs.map((q) => ({ ...q, c })))))
      .then((xs) => setAsks(xs.flat()));
  }, [convs.length]);
  const going = runs.filter(live);
  const paused = agents.filter((a) => a.paused), sick = agents.filter((a) => !a.healthy);
  const needs = asks.length + paused.length + sick.length + (esc ? esc.issues + esc.pulls : 0);
  return (
    <section className="pl-now">
      {going.length === 0 ? <p>No Run is going.</p> : going.map((r) => (
        <p key={r.id}>
          <A to={`/agents/${r.agent}`}>{r.agent}</A> {r.trigger ? <>is {r.trigger === "review" ? "reviewing" : "on"} <A to={`/runs/${r.id}`}>{item(r)}</A></> : <A to={`/runs/${r.id}`}>is chatting</A>}, {dur(secs(r, now))} in{r.state === "starting" ? ", still starting" : ""}.
        </p>
      ))}
      <div className="pl-needs">
        {asks.map((q) => <p key={q.id} className="hot"><A to={`/agents/${q.c.agent}`}>{q.c.agent}</A> asks you: <A to={`/chat/${q.c.id}`}>{q.title}</A></p>)}
        {paused.map((a) => <p key={a.name} className="hot"><A to={`/agents/${a.name}`}>{a.name}</A> is paused until {hhmm(Date.parse(a.paused_until))} UTC, its daily cap spent. Type <kbd>unpause {a.name}</kbd> to let it go on.</p>)}
        {sick.map((a) => <p key={a.name} className="hot"><A to={`/agents/${a.name}`}>{a.name}</A> is unhealthy: {a.reason}.</p>)}
        {esc && esc.issues + esc.pulls > 0 && <p className="hot">Gitea has <a href="/gitea/issues?type=assigned&state=open">{esc.issues} issues</a> and <a href="/gitea/pulls?type=assigned&state=open">{esc.pulls} pull request{esc.pulls === 1 ? "" : "s"}</a> assigned to you.</p>}
        {needs === 0 && <p>Nothing needs you.</p>}
      </div>
    </section>
  );
}

function Runs({ agents, now }) {
  const q = new URLSearchParams(location.search);
  const filters = ["agent", "state", "repo", "trigger"].filter((k) => q.get(k)).map((k) => [k, q.get(k)]);
  const { data } = useJSON(`/api/runs?limit=60&${new URLSearchParams(filters)}`);
  const runs = (data?.runs ?? []).filter((r) => !q.get("q") || item(r) === q.get("q"));
  const home = filters.length === 0 && !q.get("q");
  return (
    <>
      {home && <Now agents={agents} runs={runs} now={now} />}
      <h2 className="pl-h2">{home ? "Earlier" : `Runs where ${[...filters.map(([k, v]) => `${k} is ${v}`), q.get("q") && `the item is ${q.get("q")}`].filter(Boolean).join(" and ")}`}</h2>
      <div className="pl-log">{runs.filter((r) => !home || !live(r)).map((r) => <RunRow key={r.id} r={r} now={now} />)}</div>
    </>
  );
}

function Step({ it }) {
  const [open, setOpen] = useState(false);
  if (it.type === "message") return <div className={`pl-msg ${it.role}`}><span className="who">{it.role === "user" ? "prompt" : "agent"}</span><div>{it.role === "user" ? it.text : <Markdown>{it.text}</Markdown>}</div></div>;
  if (it.type === "question") return null;
  if (it.name === "memory") return <div className="pl-msg memory"><span className="who">memory</span><div>{it.is_error ? "Chat Memory not saved: " : "Chat Memory updated: "}{it.result ?? "…"}</div></div>;
  return (
    <div className={`pl-call ${it.is_error ? "err" : ""} ${it.result == null ? "busy" : ""}`}>
      <button onClick={() => setOpen(!open)}><span className="who">{it.name}</span>$ {it.args?.command ?? JSON.stringify(it.args)}{it.result == null && " …"}</button>
      {open && it.result != null && <pre>{it.result}</pre>}
    </div>
  );
}

function Run({ id, now }) {
  const { data: run, error, reload } = useJSON(`/api/runs/${id}`);
  const stream = useStream(run && live(run) ? run.id : null, reload);
  if (error) return <p className="pl-big">There is no Run #{id}.</p>;
  if (!run) return null;
  const items = live(run) ? stream : run.transcript;
  const ended = { succeeded: "Succeeded", failed: "Failed", timed_out: "Timed out", cancelled: "Cancelled", interrupted: "Interrupted" }[run.state];
  return (
    <>
      <p className="pl-big">
        <A to={`/agents/${run.agent}`}>{run.agent}</A> {run.trigger ? <>on <a href={run.item_url}>{run.repo}#{run.issue}</a> ({run.trigger})</> : "in a Chat Run"}.{" "}
        {ended ? `${ended} after ${dur(secs(run))}.` : <>Going for {dur(secs(run, now))}. <button className="pl-act" onClick={() => confirm(`Cancel Run #${id}?`) && send(`/api/runs/${id}/cancel`, "POST").then(reload)}>cancel #{id}</button></>}
      </p>
      <p className="pl-facts">started {run.started_at.replace("T", " ")} · {run.ended_at ? `ended ${run.ended_at.replace("T", " ")} · ` : ""}{run.tokens ?? "-"} tokens · {usd(run.cost)}{run.exit_reason ? ` · ${run.exit_reason}` : ""}</p>
      {run.transcript_expired && <p className="pl-facts">The transcript went after {run.retention_days} day{run.retention_days === 1 ? "" : "s"}; this line is what is kept.</p>}
      <div className="pl-steps">{items?.map((it, i) => it && <Step key={i} it={it} />)}</div>
    </>
  );
}

function Memory({ name }) {
  const { data: m, reload } = useJSON(`/api/agents/${name}/memory`);
  const [text, setText] = useState(null);
  if (!m) return null;
  const value = text ?? m.content, size = new TextEncoder().encode(value).length, over = size > m.max_bytes;
  return (
    <>
      <h2 className="pl-h2">Chat Memory {m.last_change ? <small>last changed {m.last_change.conversation ? <A to={`/chat/${m.last_change.conversation}`}>in Conversation #{m.last_change.conversation}</A> : "by you"}</small> : <small>never changed</small>}</h2>
      <textarea className="pl-memory" rows={10} value={value} onChange={(e) => setText(e.target.value)} />
      <p className="pl-facts">{size} of {m.max_bytes} bytes{over ? " — over the cap, nothing over it is saved" : ""} <button className="pl-act" disabled={over || text == null} onClick={() => send(`/api/agents/${name}/memory`, "PUT", { content: value }).then(() => (setText(null), reload()))}>save</button></p>
    </>
  );
}

function Agent({ name, now, refresh }) {
  const { data: a, error, reload } = useJSON(`/api/agents/${name}`);
  if (error) return <p className="pl-big">No Agent is named {name}.</p>;
  if (!a) return null;
  const cap = a.limits.daily_cost_cap;
  return (
    <>
      <p className="pl-big">{a.name} is this Ferro's {a.title}: {a.role === "implementer" ? "an" : "a"} {a.role}{a.reports_to && <> under <A to={`/agents/${a.reports_to}`}>{a.reports_to}</A></>}, on {a.model}. {a.description}</p>
      {a.paused && <p className="pl-big hot">Paused until {hhmm(Date.parse(a.paused_until))} UTC: it spent {usd(a.cap_spent)} of {usd(cap)} today. <button className="pl-act hot" onClick={() => confirm(`Unpause ${name}?`) && send(`/api/agents/${name}/unpause`, "POST").then(() => (reload(), refresh()))}>unpause {name}</button></p>}
      {!a.healthy && <p className="pl-big hot">Unhealthy: {a.reason}.</p>}
      <dl className="pl-dl">
        <dt>spent today</dt><dd>{usd(a.spent_today)}{cap != null && ` of ${usd(cap)}`}</dd>
        <dt>timeout</dt><dd>{dur(a.limits.run_timeout)}</dd>
        <dt>at once</dt><dd>{a.limits.max_concurrent_runs ?? "the Ferro's cap"}</dd>
        <dt>chat</dt><dd>{a.chatable ? <>yes, type <kbd>@{a.name}</kbd></> : "no"}</dd>
        <dt>unpaused</dt><dd>{a.last_unpause ? `${a.last_unpause.by}, ${a.last_unpause.at.replace("T", " ")}` : "never"}</dd>
      </dl>
      <h2 className="pl-h2">Its last Runs · <A to={`/?agent=${name}`}>all</A></h2>
      <div className="pl-log">{a.runs.map((r) => <RunRow key={r.id} r={r} now={now} />)}</div>
      {a.chatable && <Memory name={name} />}
    </>
  );
}

function Agents({ agents }) {
  const sorted = [...agents].sort((x, y) => ROLES.indexOf(x.role) - ROLES.indexOf(y.role));
  return <div className="pl-log">{sorted.map((a) => <A key={a.name} to={`/agents/${a.name}`} className={`pl-row agent ${a.paused || !a.healthy ? "hot" : ""}`}><span>{a.name}</span><span>{a.title}</span><span>{a.role}</span><span>{a.paused ? "paused" : a.healthy ? "healthy" : "unhealthy"}</span><span>{a.description}</span></A>)}</div>;
}

function Chats({ agents }) {
  const convs = useJSON("/api/conversations").data ?? [];
  const only = new URLSearchParams(location.search).get("agent");
  return (
    <>
      <p className="pl-big">Type <kbd>@{agents.find((a) => a.chatable)?.name ?? "agent"} and a message</kbd> on the line to start one. {agents.filter((a) => a.chatable).map((a) => a.name).join(" and ")} can chat.</p>
      <div className="pl-log">{convs.filter((c) => !only || c.agent === only).map((c) => <A key={c.id} to={`/chat/${c.id}`} className="pl-row conv"><span>#{c.id}</span><span>{c.agent}</span><span>{c.title ?? "(nothing said yet)"}</span><span>{c.updated_at.slice(5, 16).replace("T", " ")}</span></A>)}</div>
    </>
  );
}

function Question({ q, conv }) {
  const [v, setV] = useState("");
  const answer = (body) => send(`/api/conversations/${conv}/questions/${encodeURIComponent(q.id)}/answer`, "POST", body);
  if (q.answer) return <div className="pl-msg assistant"><span className="who">asked</span><div>{q.title} — you said {q.answer.value ?? (q.answer.cancelled ? "nothing (cancelled)" : q.answer.confirmed ? "yes" : "no")}.</div></div>;
  return (
    <div className="pl-ask">
      <p>{q.title}</p>
      {q.kind === "choice" && q.options.map((o) => <button key={o} className="pl-act hot" onClick={() => answer({ value: o })}>{o}</button>)}
      {q.kind === "confirm" && <><button className="pl-act hot" onClick={() => answer({ confirmed: true })}>yes</button><button className="pl-act hot" onClick={() => answer({ confirmed: false })}>no</button></>}
      {q.kind === "text" && <><input value={v} onChange={(e) => setV(e.target.value)} /><button className="pl-act hot" onClick={() => answer({ value: v })}>answer</button></>}
      <button className="pl-act" onClick={() => answer({ cancelled: true })}>don't answer</button>
    </div>
  );
}

function Chat({ c, stream }) {
  const all = [...(c?.history ?? []), ...stream].filter(Boolean);
  const open = all.filter((x) => x.type === "question" && !x.answer);
  return (
    <>
      {open.map((q) => <Question key={q.id} q={q} conv={c.id} />)}
      <div className="pl-steps chat">{all.slice().reverse().map((it, i) => (it.type === "question" ? it.answer && <Question key={i} q={it} conv={c.id} /> : <Step key={i} it={it} />))}</div>
    </>
  );
}

export default function VariantLine({ path }) {
  const r = route(path);
  const now = useNow();
  const { data: agents, reload } = useJSON("/api/agents");
  const conv = useJSON(r.view === "chat" ? `/api/conversations/${r.id}` : null);
  const [run, setRun] = useState(null);
  useEffect(() => setRun(null), [r.id]);
  const chatRun = run ?? conv.data?.run;
  const stream = useStream(r.view === "chat" ? chatRun : null);
  const say = (text) => send(`/api/conversations/${r.id}/messages`, "POST", { text }).then((m) => setRun(m.run));
  return (
    <div className="pl">
      <div className="pl-top"><A to="/">ferro</A><button className="pl-act" onClick={() => fetch("/auth/logout", { method: "POST" }).then(() => alert("Signed out (prototype)."))}>sign out</button></div>
      <Line r={r} agents={agents ?? []} chatWith={r.view === "chat" ? conv.data?.agent : null} onSay={say} />
      <main className="pl-main">
        {r.view === "runs" && <Runs agents={agents ?? []} now={now} key={location.search} />}
        {r.view === "run" && <Run id={r.id} now={now} key={r.id} />}
        {r.view === "agent" && <Agent name={r.id} now={now} refresh={reload} key={r.id} />}
        {r.view === "agents" && <Agents agents={agents ?? []} />}
        {r.view === "chats" && <Chats agents={agents ?? []} />}
        {r.view === "chat" && <Chat c={conv.data} stream={stream} />}
      </main>
    </div>
  );
}
