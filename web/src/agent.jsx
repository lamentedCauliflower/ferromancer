// The Agent note (`agent <name>`, `memory <name>`), beside the tree: what the Agent is and costs, its Task Runs and Conversations, and (for a chatable one) its Chat Memory
// editor. It asks on the line to unpause (confirm.js), like `agent unpause`. `focus` (`memory <name>`) puts the caret in the editor.
import { useEffect, useRef, useState } from "react";
import { ask } from "./confirm.js";
import { api, click, failure, loading, navigate, refresh, startChat, usd, useDraft, useJSON } from "./data.js";
import { runsLink, unpauseConfirm } from "./line.js";
import { duration } from "./runs.jsx";

export const utc = (iso) => `${iso.slice(0, 16).replace("T", " ")} UTC`; // RFC 3339, as the API has its times
// The cap is in bytes of UTF-8, as the backend counts it, not in characters.
const bytes = (s) => new TextEncoder().encode(s).length;

// Chat Memory: the whole file as Markdown, saved as it stands. The cap is the backend's (a 413 carrying its message) and this editor's (the counter and a disabled
// save), so an over-long one is never sent; the last change says which Conversation wrote it, or that the Operator did, so a wrong note can be found where it came from.
function Memory({ name, focus }) {
  const url = `/api/agents/${encodeURIComponent(name)}/memory`;
  const [memory, error] = useJSON(url);
  const [text, setText] = useDraft(`memory:${name}`, null); // null: not edited, the file as it stands; an edit survives leaving the note
  const [failed, setFailed] = useState(null);
  const box = useRef();
  useEffect(() => {
    if (!focus || !memory) return;
    box.current.focus();
    box.current.nextElementSibling?.scrollIntoView({ block: "nearest" }); // the counter, "not saved yet" and save, which the note's box may hide
  }, [focus, memory != null]);
  useEffect(() => { if (text === memory?.content) setText(null); }, [memory]); // after a save, the edit stays until the reload shows it
  if (!memory) return <p>{loading("Chat Memory", error)}</p>;
  const value = text ?? memory.content, size = bytes(value), over = size > memory.max_bytes, dirty = value !== memory.content, last = memory.last_change;
  const save = () =>
    api(url, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ content: value }) })
      .then((r) => (r.ok ? (setFailed(null), refresh()) : failure(r)))
      .catch((e) => setFailed(e.message));
  return (
    <>
      <p className="quiet">
        {last ? <>last changed {utc(new Date(last.at * 1000).toISOString())} {last.conversation != null ? <>in <a href={`/chat/${last.conversation}`} onClick={click(`/chat/${last.conversation}`)}>Conversation #{last.conversation}</a></> : `by the Operator${last.actor ? ` (${last.actor})` : ""}`}</> : "never changed"}
      </p>
      <textarea ref={box} rows={7} value={value} aria-label="Chat Memory (Markdown)" spellCheck={false} onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && document.querySelector(".line input").focus()} />
      <p className="quiet">
        {size} / {memory.max_bytes} bytes{dirty && <span className="bad"> · not saved yet</span>}{over && <span className="bad"> · Over the cap: shorten it. Nothing over the cap is saved.</span>}{" "}
        <button disabled={over || !dirty} onClick={save}>save</button>
      </p>
      {failed && <p className="bad">Could not save Chat Memory: {failed}</p>}
    </>
  );
}

export function AgentNote({ name, focus }) {
  const [a, error] = useJSON(`/api/agents/${encodeURIComponent(name)}`, 5000);
  const convs = useJSON(a?.chatable ? "/api/conversations" : null)[0]?.filter((c) => c.agent === name) ?? [];
  const [refused, setRefused] = useState(null); // why `new` started no Conversation
  if (!a) return <section className="runs note"><p>{loading("Agent", error)}</p></section>;
  const cap = a.limits.daily_cost_cap, all = runsLink({ agent: name });
  return (
    <section className="runs note" aria-label={`Agent ${name}`}>
      <h1>{a.name}</h1>
      <p>{a.description}</p>
      <p className="quiet">
        {a.title ? `${a.title} (${a.role})` : a.role} · {a.model} · reports to {a.reports_to ? <a href={`/agents/${a.reports_to}`} onClick={click(`/agents/${a.reports_to}`)}>{a.reports_to}</a> : "you"} · {usd(a.spent_today)}
        {cap != null && ` of ${usd(cap)}`} today{cap != null && a.cap_spent !== a.spent_today && ` (${usd(a.cap_spent)} counts since the last unpause)`} · timeout {a.limits.run_timeout} s
        · {a.limits.max_concurrent_runs != null ? `${a.limits.max_concurrent_runs} Runs at once` : "Runs at once up to the Ferro's cap"}
      </p>
      <p className="quiet">last unpause: {a.last_unpause ? `${a.last_unpause.by}, ${utc(a.last_unpause.at)}` : "never"}</p>
      {a.paused && <p className="bad">paused until {utc(a.paused_until)}: today's cap is spent. <button onClick={() => ask(unpauseConfirm(name))}>unpause</button></p>}
      {!a.healthy && <p className="bad">broken: {a.reason}</p>}
      <h2>Task Runs</h2>
      {a.runs.map((r) => (
        <a key={r.id} href={`/runs/${r.id}`} onClick={click(`/runs/${r.id}`)} className={`run s-${r.state}`}>
          <span className="id">{r.id}</span>
          <span className="item">{r.repo ? `${r.repo}#${r.issue}` : "-"}</span>
          <span className={`state ${r.state}`}>{r.state.replace("_", " ")}</span>
          <span className="duration">{duration(r)}</span>
        </a>
      ))}
      <a className="older" href={all.to} onClick={click(all.to)}>… all: {all.command}</a>
      {a.chatable && (
        <>
          <div className="heading"><h2>Conversations</h2><button onClick={() => startChat({ agent: name }).then((s) => (s.to ? navigate(s.to) : setRefused(s.error)))}>new</button></div>
          {refused && <p className="bad">{refused}</p>}
          <div className="convs">
            {convs.map((c) => <a key={c.id} href={`/chat/${c.id}`} onClick={click(`/chat/${c.id}`)} className="run"><span className="id">{c.id}</span><span className="item">{c.title ?? "nothing yet"}</span></a>)}
          </div>
          <h2>Chat Memory</h2>
          <Memory name={name} focus={focus} />
        </>
      )}
    </section>
  );
}
