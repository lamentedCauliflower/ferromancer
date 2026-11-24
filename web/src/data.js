// Routes, navigation and cached GETs, shared by the shell and the views it hosts. Few routes, so no router: the server returns the page for
// every client path.
import { useEffect, useState } from "react";

export function route(path) {
  let m;
  if ((m = path.match(/^\/runs\/(\d+)\/?$/))) return { view: "run", id: m[1] };
  if ((m = path.match(/^\/agents\/([^/]+)\/?$/))) return { view: "agent", id: decodeURIComponent(m[1]) };
  if ((m = path.match(/^\/chat\/(\d+)\/?$/))) return { view: "chat", id: m[1] };
  if (/^\/chat\/?$/.test(path)) return { view: "chats" };
  if (/^\/agents\/?$/.test(path)) return { view: "agents" };
  return { view: "runs" };
}

// The URL's path and query, so a change of filter counts as a new view.
export function useRoute() {
  const [at, setAt] = useState(location.pathname + location.search);
  useEffect(() => {
    const on = () => setAt(location.pathname + location.search);
    addEventListener("popstate", on);
    return () => removeEventListener("popstate", on);
  }, []);
  return at;
}

export const navigate = (to) => {
  if (to !== location.pathname + location.search) history.pushState(null, "", to);
  dispatchEvent(new PopStateEvent("popstate"));
};

// The onClick of a link that stays in the SPA unless the browser wants it elsewhere (new tab, etc.).
export const click = (to) => (e) => {
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
  e.preventDefault();
  navigate(to);
};

// Every GET is remembered by URL, so a view drawn again starts from what it last showed instead of empty, then refreshes.
const cache = new Map();
export const cached = (url) => cache.get(url) ?? null;
export const getJSON = (url) =>
  fetch(url).then(async (r) => {
    if (!r.ok) throw Object.assign(new Error(`${r.status} ${await r.text()}`.trim()), { status: r.status });
    const data = await r.json();
    cache.set(url, data);
    return data;
  });
// What a view needs before it can draw: from the cache if it is there (the view refreshes it itself), else fetched. null when there is no such thing.
export const prefetch = (url) => (cache.has(url) ? Promise.resolve(cache.get(url)) : getJSON(url).catch((e) => (e.status === 404 ? null : Promise.reject(e))));

// `url` polled every `every` ms when given; null for no request. Never shows another URL's data.
export function useJSON(url, every) {
  const [state, setState] = useState(() => ({ data: cached(url), url }));
  if (state.url !== url) setState({ data: cached(url), url });
  useEffect(() => {
    if (!url) return;
    let stale = false;
    const load = () => getJSON(url).then((data) => !stale && setState({ data, url }), () => {});
    load();
    const t = every && setInterval(load, every);
    return () => { stale = true; clearInterval(t); };
  }, [url, every]);
  return state.data;
}
