// The shell of the UI: a thin top bar, one command line pinned in the same place on every view, the Agents as a tree of lights under "you" fixed beside it,
// the answer (whatever view the URL names) next to the tree, and a ticker along the bottom. It is plain React and CSS.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { answer, ask, useAsking } from "./confirm.js";
import { click, lookup, logout, navigate, prefetch, route, startChat, useJSON, useRoute } from "./data.js";
import { Escalations, needOf, stateOf } from "./home.jsx";
import { past, remember } from "./history.js";
import { complete, hint, live, parse } from "./line.js";
import { runsApi } from "./runs.jsx";

const ROLES = ["owner", "planner", "implementer", "reviewer"];
const SX = 132, SY = 118; // the tree's spacing, in px at 1440×900, where it is the prototype's; the CSS zooms it by `--s` (Tree)

// A tidy tree: leaves left to right, a parent centred over its children, children ordered by Role. The Nix assertions guarantee every `reportsTo`
// names an Agent and there is no cycle, so this does not defend against either.
// ponytail: laid out for about 15 Agents; past that a wide screen scrolls the tree sideways in its box (a narrow one zooms it, see Tree).
function layout(agents) {
  const kids = new Map(), pos = new Map(); // Maps: an Agent may be named `constructor`
  let x = 0;
  [...agents].sort((a, b) => ROLES.indexOf(a.role) - ROLES.indexOf(b.role)).forEach((a) => kids.set(a.reports_to ?? "@op", [...(kids.get(a.reports_to ?? "@op") ?? []), a.name]));
  const place = (n, depth) => {
    const ch = kids.get(n) ?? [];
    ch.forEach((c) => place(c, depth + 1));
    pos.set(n, { x: ch.length ? (pos.get(ch[0]).x + pos.get(ch.at(-1)).x) / 2 : x++, y: depth });
  };
  place("@op", 0);
  return { pos, kids, w: x, h: Math.max(...[...pos.values()].map((p) => p.y)) + 1 };
}

// `flare` counts the steps of the open Run, for its Agent's light only; each lights the dot afresh (the key restarts the animation).
// Under it, what the Agent needs of the Operator (home.jsx `needOf`); a paused or broken light's state says so already, so its name does not say it twice.
function Light({ a, p, state, need, here, flare, named }) {
  const to = `/agents/${encodeURIComponent(a.name)}`;
  return (
    <a href={to} onClick={click(to)} className={`node ${state}${named ? " hint" : ""}`} style={{ left: p.x * SX, top: p.y * SY }} aria-current={here ? "page" : undefined} aria-label={`${a.name}, ${a.title ?? a.role}: ${state}${need && need !== state ? `, ${need}` : ""}`}>
      <span className="name">{a.name}</span>
      <span className="sub" title={a.title ?? a.role}>{a.title ?? a.role}</span>
      <span key={flare} className={flare ? "dot flare" : "dot"} />
      {need && <span className="need">{need}</span>}
    </a>
  );
}

// `named` is the Agents the half-typed line names (null for none): they and their links to their manager stand out, and the rest dim.
function Tree({ agents, runs, asks, esc, here, flare, named }) {
  const { pos, kids, w, h } = layout(agents);
  // The tree is zoomed (`--s`, main.css) with the viewport: from the prototype's size at 1440×900 up to filling its part of a large screen, as long as it fits its box.
  // In the narrow single column it shrinks with the width as the prototype's did, and further by the ratio of its box to its canvas, measured at no zoom, so any number of Agents fits.
  const box = useRef();
  useLayoutEffect(() => {
    const fit = () => {
      const el = box.current;
      const narrow = matchMedia("(max-width: 760px)").matches;
      el.style.setProperty("--s", 1);
      const room = (narrow ? el.clientWidth : parseFloat(getComputedStyle(el).maxWidth)) / el.scrollWidth; // a wide screen's box is as wide as the tree, up to its max-width
      el.style.setProperty("--s", narrow ? Math.min(1, room) : Math.max(1, Math.min(innerWidth / 1440, (innerHeight - 270) / 630, room)));
    };
    fit();
    const watch = new ResizeObserver(fit); // the shell's width: a window resize, and a page scrollbar appearing, which no `resize` tells of
    watch.observe(box.current.parentElement);
    return () => watch.disconnect();
  }, [w, h]);
  // A line stops short of the child's name, which stands over its light.
  const lines = [...kids].flatMap(([p, cs]) => cs.map((c) => {
    const a = pos.get(p), b = pos.get(c);
    return <path key={c} className={named?.includes(c) ? "hint" : undefined} d={`M${a.x * SX},${a.y * SY + 8} V${a.y * SY + 34} H${b.x * SX} V${Math.max(a.y * SY + 34, b.y * SY - 16 - 9 * c.length)}`} />;
  }));
  return (
    <div ref={box} className={named ? "tree hinting" : "tree"} role="group" aria-label="Agents" style={{ "--h": h }}>
      <div className="canvas" style={{ width: w * SX, height: (h - 1) * SY }}>
        <svg>{lines}</svg>
        <span className="node you" role="img" aria-label="you, the Operator" style={{ left: pos.get("@op").x * SX, top: 0 }}>
          <span className="name">you</span>
          <span className="dot" />
        </span>
        {esc && esc.issues + esc.pulls > 0 && <span className="node" style={{ left: pos.get("@op").x * SX, top: 0 }}><span className="need"><Escalations esc={esc} /></span></span>}
        {agents.map((a) => <Light key={a.name} a={a} p={pos.get(a.name)} state={stateOf(a, runs)} need={needOf(a, asks)} here={here === a.name} flare={here === a.name ? flare : 0} named={named?.includes(a.name)} />)}
      </div>
    </div>
  );
}

// What the line says to do: print, open a view, or ask. A view of a numbered thing is looked up first (fresh, never from the cache), so a Run or Conversation
// that is not there is told on the line rather than shown as an error page, and a Chat Run goes to its Conversation. While a question is asked (confirm.js) the
// next Enter answers it, whatever the line holds. The keys are a shell's: Tab completes (a second Tab lists the candidates, each further one walks them), ↑/↓ walk the history,
// Ctrl-C clears the line (copies when text is selected in it) and Esc the output and leaves the line. `onHint` is told the Agents the line names, as one string of names.
function Line({ path, ferro, onHint, lost }) {
  const [text, setText] = useState("");
  const [out, setOut] = useState("");
  const [list, setList] = useState(null); // the candidates a second Tab listed, where they go and the one walked to: { start, end, words, active }
  const asking = useAsking();
  const input = useRef();
  const tabbed = useRef(false); // the last key was a Tab that completed nothing more
  const walking = useRef(null); // { at, draft } while ↑/↓ walk the history
  const caret = useRef(null); // where to put the caret once a completion is drawn
  useEffect(() => {
    if (caret.current === null) return;
    input.current.setSelectionRange(caret.current, caret.current);
    caret.current = null;
  });
  useEffect(() => onHint(hint(text, ferro).join(" ")), [text, ferro]);
  useEffect(() => { if (asking) input.current.focus(); }, [asking]);
  useEffect(() => {
    const on = (e) => {
      if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey || e.target.closest("textarea, input, select, [contenteditable]")) return;
      e.preventDefault();
      input.current.focus();
    };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  }, []);
  const signOut = async () => {
    const out = await logout();
    return out.ok || setOut(`logout: ${out.status} ${await out.text()}`.trim());
  };
  const busy = useRef(false); // a start or a check is on its way: another Enter would do it twice
  const enter = async () => {
    if (busy.current) return;
    walking.current = null;
    setList(null);
    busy.current = true;
    try { await go(); } finally { busy.current = false; }
  };
  const go = async () => {
    if (asking) return (setText(""), setOut(await answer(text)));
    let c = parse(text, ferro);
    if (c.type === "empty") return;
    remember(text.trim());
    if (c.type === "error") return setOut([c.message, c.suggestion && `did you mean "${c.suggestion}"?`].filter(Boolean).join("\n"));
    if (c.type === "start") {
      const started = await startChat(c.start);
      setOut(started.error ?? "");
      return started.to && (setText(""), navigate(started.to));
    }
    if (c.type === "logout") return signOut();
    if (c.check) {
      const found = await lookup(c.check.url).catch((e) => e); // a failure other than "not there" is told too, not taken for "there"
      if (found === null) return setOut(c.check.error);
      if (found instanceof Error) return setOut(`${text.trim().split(/\s+/)[0]}: ${found.message}`);
      const then = c.check.then?.(found);
      if (then?.error) return setOut(then.error);
      if (then?.to) c = { ...c, to: then.to };
    }
    setText("");
    if (c.type === "print") setOut(c.lines.join("\n"));
    else if (c.type === "confirm") ask(c.confirm);
    else navigate(c.to);
  };
  // `word` takes the place of the word `at` spans; with `active`, the list stays open on it.
  const put = (at, word, active) => {
    const value = input.current.value;
    setText(value.slice(0, at.start) + word + value.slice(at.end));
    caret.current = at.start + word.length;
    setList(active === undefined ? null : { ...at, end: at.start + word.length, active });
  };
  // Complete the common prefix, with a space after a lone candidate. With nothing more to complete, a second Tab lists the candidates, and the next ones walk them.
  const tab = () => {
    if (list) {
      const next = (list.active + 1) % list.words.length;
      return put(list, list.words[next], next);
    }
    const value = input.current.value, c = complete(value, input.current.selectionStart, ferro);
    const word = c.words.length === 1 && c.end === value.length && !c.common.endsWith("#") ? `${c.common} ` : c.common;
    if (c.words.length && word !== value.slice(c.start, c.end)) put(c, word);
    else if (c.words.length && tabbed.current) setList({ ...c, active: -1 });
    tabbed.current = true;
  };
  const step = (dir) => {
    const h = past(), w = walking.current ?? { at: h.length, draft: input.current.value };
    const at = Math.max(0, Math.min(h.length, w.at + dir));
    walking.current = at === h.length ? null : { ...w, at };
    setText(at === h.length ? w.draft : h[at]);
  };
  const keys = (e) => {
    if (e.key === "Enter") return enter();
    if (e.ctrlKey && e.key === "c" && input.current.selectionStart !== input.current.selectionEnd) return; // the browser copies what is selected
    if (e.key === "Tab" && !e.shiftKey) return (e.preventDefault(), tab());
    tabbed.current = false;
    setOut(""), setList(null);
    if (e.key === "Escape" || (e.ctrlKey && e.key === "c")) { // a question on the line is withdrawn too
      e.preventDefault();
      ask(null);
      if (e.key === "Escape") input.current.blur();
      else setText("");
    } else if (e.key === "ArrowUp" || e.key === "ArrowDown") (e.preventDefault(), step(e.key === "ArrowUp" ? -1 : 1));
  };
  const eg = ferro.agents.find((a) => a.chatable) ?? ferro.agents[0]; // the examples on the empty line name an Agent of this Ferro
  return (
    <>
      <header className="top">
        <a href="/" onClick={click("/")}>ferro</a>
        <Clock />
        {lost && <span className="lost" role="status">lost contact with the Ferro · what you see may be stale · retrying</span>}
        <button type="button" onClick={signOut}>sign out</button>
      </header>
      <div className="line">
        <label>
          <span className="prompt">ferro:{path}$</span>
          <input ref={input} aria-label="Command line" value={text} spellCheck={false} autoComplete="off" autoCapitalize="off"
            placeholder={eg?.chatable ? `chat ${eg.name}` : "runs --state failed"} /* one example: at the line's size two do not fit 1440 */
            role="combobox" aria-autocomplete="list" aria-expanded={!!list} aria-controls={list ? "completions" : undefined} aria-activedescendant={list?.active >= 0 ? `completion-${list.active}` : undefined}
            onChange={(e) => (setText(e.target.value), (walking.current = null))} onKeyDown={keys} />
          <button type="button" className="tab" aria-label="Complete (Tab)" onMouseDown={(e) => e.preventDefault()} onClick={() => (tab(), input.current.focus())}>⇥</button>
        </label>
        <p className="hint">/ to type · Tab completes · Esc then Tab leaves the line · ↑↓ history · help lists what it takes</p>
        <output aria-live="polite">
          {asking ? asking.question : list ? (
            <ul id="completions" role="listbox" aria-label="Completions">
              {list.words.map((w, i) => <li key={w} id={`completion-${i}`} role="option" aria-selected={i === list.active} onMouseDown={(e) => e.preventDefault()} onClick={() => (put(list, w), input.current.focus())}>{w}</li>)}
            </ul>
          ) : out}
        </output>
      </div>
    </>
  );
}

// The top bar's clock, in UTC as every time in the Ferro is.
function Clock() {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 10000);
    return () => clearInterval(t);
  }, []);
  return <span>{new Date(now).toISOString().slice(11, 16)} UTC</span>;
}

// What a view needs before it can draw without a blank frame.
function needs(key) {
  const [path, search] = key.split("?");
  const r = route(path), enc = encodeURIComponent;
  if (r.view === "run") return prefetch(`/api/runs/${r.id}`);
  if (r.view === "chat") return prefetch(`/api/conversations/${r.id}`);
  if (r.view === "agent") return prefetch(`/api/agents/${enc(r.id)}`).then((a) => a?.chatable && Promise.all([prefetch(`/api/agents/${enc(r.id)}/memory`), prefetch("/api/conversations")]));
  if (r.view === "chats") return prefetch("/api/conversations");
  if (r.view === "runs") return prefetch(runsApi(search));
  return Promise.resolve(); // the home note and `agents` read what the shell polls
}

// The view a URL names, held back until its data is in or 600 ms have passed: the old view stays up meanwhile.
function useShown(wanted) {
  const [shown, setShown] = useState(wanted);
  useEffect(() => {
    if (wanted === shown) return;
    let done = false;
    const show = () => { if (!done) { done = true; setShown(wanted); } };
    needs(wanted).then(show, show);
    const t = setTimeout(show, 600);
    return () => { done = true; clearTimeout(t); };
  }, [wanted]);
  return shown;
}

// `children(shown, ferro)` draws the answer for the view held up (a path with its query), from what the shell polls: null until it is in.
export function Shell({ children }) {
  const wanted = useRoute();
  const shown = useShown(wanted);
  useEffect(() => ask(null), [wanted]); // a question on the line is about the view the Operator left
  const r = route(shown.split("?")[0]);
  const [agents, agentsError] = useJSON("/api/agents", 5000), [latest, runsError] = useJSON("/api/runs?limit=60", 5000);
  const [asks, asksError] = useJSON("/api/questions", 5000), [esc, escError] = useJSON("/api/escalations", 5000);
  const runs = latest?.runs;
  const [named, setNamed] = useState(""); // the Agents the line names, as the names with a space between
  const ferro = { agents, runs, asks, esc, escError, error: agentsError ?? runsError ?? asksError };
  // The Agent being viewed: the Agent note's own, or the Agent of the open Run or Conversation.
  const [open] = useJSON(r.view === "run" ? `/api/runs/${r.id}` : r.view === "chat" ? `/api/conversations/${r.id}` : null);
  const here = r.view === "agent" ? r.id : open?.agent;
  // Each step of the open Run's stream (data.js) flares its Agent's light; a view of its own starts from none.
  const [steps, setSteps] = useState(0);
  useEffect(() => {
    const on = () => setSteps((n) => n + 1);
    addEventListener("step", on);
    return () => removeEventListener("step", on);
  }, []);
  useEffect(() => setSteps(0), [shown]);
  return (
    <div className="shell">
      <Line path={wanted.split("?")[0]} ferro={{ agents: agents ?? [], runs: runs ?? [] }} onHint={setNamed} lost={ferro.error} />
      <Tree agents={agents ?? []} runs={runs ?? []} asks={asks ?? []} esc={esc} here={here} flare={steps} named={named ? named.split(" ") : null} />
      <main className="answer">{children(shown, ferro)}</main>
      <footer className="ticker">
        {(runs ?? []).filter((x) => x.conversation == null && !live(x)).slice(0, 6).map((x) => <a key={x.id} href={`/runs/${x.id}`} onClick={click(`/runs/${x.id}`)} className={x.state}>{x.id} {x.agent} {x.state.replace("_", " ")}</a>)}
      </footer>
    </div>
  );
}
