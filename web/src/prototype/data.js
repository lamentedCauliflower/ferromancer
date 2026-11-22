// PROTOTYPE, throw away: data hooks the three variants share, so each variant file is only its rendering.
import { useEffect, useState } from "react";

export const getJSON = (url) =>
  fetch(url).then((r) => (r.ok ? r.json() : r.text().then((t) => Promise.reject(new Error(`${r.status} ${t}`)))));
export const send = (url, method, body) =>
  fetch(url, { method, headers: { "Content-Type": "application/json" }, body: body && JSON.stringify(body) }).then((r) =>
    r.ok || r.status === 409 ? (r.status === 204 || r.status === 409 ? null : r.json()) : r.text().then((t) => Promise.reject(new Error(`${r.status} ${t}`))),
  ).then((x) => (dispatchEvent(new Event("ferro:changed")), x));

// One wording per confirmation, used by the line and by the buttons alike.
export const sure = {
  cancel: (id) => confirm(`Cancel Task Run #${id}? Its processes are stopped and it cannot be resumed.`),
  unpause: (name) => confirm(`Unpause ${name}? It may spend up to its daily cost cap again from now.`),
};

// Every GET is remembered by URL, so a view drawn again starts from what it last showed instead of empty, then refreshes.
const cache = new Map();
export const prefetch = (url) => (cache.has(url) ? Promise.resolve(cache.get(url)) : getJSON(url).then((d) => (cache.set(url, d), d)));
export const cached = (url) => cache.has(url);

export function useJSON(url) {
  const [state, setState] = useState(() => ({ data: cache.get(url) ?? null, error: null, url }));
  const [n, setN] = useState(0);
  if (state.url !== url) setState({ data: cache.get(url) ?? null, error: null, url }); // never show another URL's data
  useEffect(() => {
    if (!url) return;
    let stale = false;
    getJSON(url).then((data) => (cache.set(url, data), !stale && setState({ data, error: null, url })), (e) => !stale && setState((s) => ({ ...s, error: e.message })));
    return () => { stale = true; };
  }, [url, n]);
  useEffect(() => { const on = () => setN((x) => x + 1); addEventListener("ferro:changed", on); return () => removeEventListener("ferro:changed", on); }, []);
  return { ...state, reload: () => setN((x) => x + 1) };
}

// A live Run's transcript, upserted by index as the Run page does.
const streams = new Map();
export function useStream(runId, onEnd) {
  const [items, setItems] = useState(() => streams.get(runId) ?? []);
  const [seen, setSeen] = useState(runId);
  if (seen !== runId) { setSeen(runId); setItems(streams.get(runId) ?? []); }
  useEffect(() => { if (runId != null) streams.set(runId, items); }, [runId, items]);
  useEffect(() => {
    if (runId == null) return;
    const es = new EventSource(`/api/runs/${runId}/events`);
    es.addEventListener("item", (e) => {
      const { index, item } = JSON.parse(e.data);
      setItems((xs) => Object.assign([...xs], { [index]: item }));
    });
    es.addEventListener("end", () => (es.close(), onEnd?.()));
    return () => es.close();
  }, [runId]);
  return items;
}

export function useNow(ms = 1000) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => { const t = setInterval(() => setNow(Date.now()), ms); return () => clearInterval(t); }, [ms]);
  return now;
}

export const live = (r) => r.state === "starting" || r.state === "running";
export const secs = (r, now = Date.now()) => Math.round(((r.ended_at ? Date.parse(r.ended_at) : now) - Date.parse(r.started_at)) / 1000);
export const dur = (s) => (s < 60 ? `${s}s` : s < 3600 ? `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, "0")}s` : `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`);
export const usd = (x) => (x == null ? "-" : `$${x.toFixed(x < 1 ? 4 : 2)}`);
export const hhmm = (t) => new Date(t).toISOString().slice(11, 16);
export const item = (r) => (r.repo ? `${r.repo.split("/")[1]}#${r.issue}` : "chat");
export const ROLES = ["owner", "planner", "implementer", "reviewer"];

// Routes as the real app has them; `go` keeps the variant in the URL, so a shared link opens the same design.
export function route(path) {
  let m;
  if ((m = path.match(/^\/runs\/(\d+)\/?$/))) return { view: "run", id: m[1] };
  if ((m = path.match(/^\/agents\/([^/]+)\/?$/))) return { view: "agent", id: decodeURIComponent(m[1]) };
  if ((m = path.match(/^\/chat\/(\d+)\/?$/))) return { view: "chat", id: m[1] };
  if (/^\/chat\/?$/.test(path)) return { view: "chats" };
  if (/^\/agents\/?$/.test(path)) return { view: "agents" };
  return { view: "runs" };
}
export function go(to) {
  const v = new URLSearchParams(location.search).get("variant");
  const u = new URL(to, location.origin);
  if (v) u.searchParams.set("variant", v);
  history.pushState(null, "", u.pathname + u.search);
  scrollTo(0, 0);
  dispatchEvent(new PopStateEvent("popstate"));
}
export const click = (to) => (e) => {
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
  e.preventDefault();
  go(to);
};
