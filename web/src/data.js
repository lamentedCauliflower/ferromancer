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
  if (/^\/runs\/?$/.test(path)) return { view: "runs" };
  return { view: "home" };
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

// Replaces the URL in the history instead of adding to it (a Run that is a Conversation, say), and shows it.
export const redirect = (to) => {
  history.replaceState(null, "", to);
  dispatchEvent(new PopStateEvent("popstate"));
};

// An entry `navigate` pushed says so in its state, so the one before it is a view of this app.
export const navigate = (to) => {
  if (to !== location.pathname + location.search) history.pushState({ app: true }, "", to);
  dispatchEvent(new PopStateEvent("popstate"));
};

// The onClick of a link that stays in the SPA unless the browser wants it elsewhere (new tab, etc.).
export const click = (to) => (e) => {
  if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
  e.preventDefault();
  navigate(to);
};

// The onClick of a pane's `close`: back to the list the Operator came from when this entry was reached from a view of this app, else a link to `plain`.
export const close = (plain) => (e) => {
  if (history.state?.app && !(e.metaKey || e.ctrlKey || e.shiftKey || e.button)) (e.preventDefault(), history.back());
  else click(plain)(e);
};

// Every API call goes through here: a session that has lapsed answers 401, and the page goes to the Gitea login whichever call found out. Once the page is on its
// way out (by a 401 or by `logout`) no later 401 starts another navigation: it would replace the first, and `logout`'s Gitea sign-out with it.
let leaving = false;
// The login returns to this page (`next`) once signed in again.
export const api = (url, init) => fetch(url, init).then((r) => (r.status === 401 && !leaving && ((leaving = true), location.assign(`/auth/login?next=${encodeURIComponent(location.pathname + location.search)}`)), r));

// `logout`: the Ferro's session ends with a POST, then the page goes to Gitea's sign-out, which has a session of its own that would sign the Operator straight back in.
// The page is leaving from the POST on, so a poll that finds the session gone meanwhile cannot send it to the login; the POST failing frees it again.
export async function logout() {
  leaving = true;
  const out = await post("/auth/logout");
  if (out.ok) location.assign("/gitea/user/logout");
  else leaving = false;
  return out;
}

export const failure = (r) => r.text().then((t) => Promise.reject(new Error(`${r.status} ${t}`)));
// A POST (with a JSON body when given) that answers with the response, or a failed one standing for a network error.
export const post = (url, body) =>
  api(url, { method: "POST", ...(body && { headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) }) })
    .catch((e) => ({ ok: false, status: 0, text: async () => e.message }));

// `chat <name> [message]`: a new Conversation with the Agent, the message sent into it, and where to go ({ to }). { error } is what the line says: the API's own reason when it
// refuses the Conversation (not chatable, unknown, paused), or that the message did not go (the Conversation is there to try again in).
export async function startChat({ agent, message }) {
  const made = await post("/api/conversations", { agent });
  if (!made.ok) return { error: `chat: ${(await made.text()).trim()}` };
  const { id } = await made.json();
  const sent = message && (await post(`/api/conversations/${id}/messages`, { text: message }));
  return { to: `/chat/${id}`, error: sent && !sent.ok ? `chat: could not send: ${sent.status} ${await sent.text()}`.trim() : undefined };
}

// Money, one way everywhere: cents, or four places under a cent so a cheap Run is not $0.00. null is "-".
export const usd = (x) => (x == null ? "-" : `$${x.toFixed(x < 0.01 ? 4 : 2)}`);

// What the Operator has typed and not yet sent or saved, by where (`key`), so leaving a view and coming back finds it still there, for as long as the page lives.
// `empty` is the value that means no draft; setting it forgets the draft.
const drafts = new Map();
export function useDraft(key, empty) {
  const [value, setValue] = useState(() => (drafts.has(key) ? drafts.get(key) : empty));
  const set = (x) => setValue((old) => {
    const v = typeof x === "function" ? x(old) : x;
    v === empty ? drafts.delete(key) : drafts.set(key, v);
    return v;
  });
  return [value, set];
}

// Every GET is remembered by URL, so a view drawn again starts from what it last showed instead of empty, then refreshes.
const cache = new Map();
export const cached = (url) => cache.get(url) ?? null;
export const getJSON = (url) =>
  api(url).then(async (r) => {
    if (!r.ok) throw Object.assign(new Error(`${r.status} ${await r.text()}`.trim()), { status: r.status });
    const data = await r.json();
    cache.set(url, data);
    return data;
  });
// Asks the API, never the cache. null when there is no such thing.
export const lookup = (url) => getJSON(url).catch((e) => (e.status === 404 ? null : Promise.reject(e)));
// What a view needs before it can draw: from the cache if it is there (the view refreshes it itself), else fetched.
export const prefetch = (url) => (cache.has(url) ? Promise.resolve(cache.get(url)) : lookup(url));

// Every GET a mounted `useJSON` is showing, so that a mutation (cancel, unpause, save, send) can refresh everything shown, not only what polls next.
const loaders = new Set();
export const refresh = () => loaders.forEach((load) => load());

// `url` polled every `every` ms when given; null for no request. Never shows another URL's data. [data, error]: the last failure (as `getJSON` words it, or the
// network's) stays beside the data until the next success, so a view says what went wrong instead of "Loading…" and a poll that fails keeps the data.
export function useJSON(url, every) {
  const [state, setState] = useState(() => ({ data: cached(url), url, error: null }));
  if (state.url !== url) setState({ data: cached(url), url, error: null });
  useEffect(() => {
    if (!url) return;
    let stale = false, out = false; // out: a request is on its way, and a poll does not send another (a hung server would be sent one more every tick)
    const load = () => {
      if (out) return;
      out = true;
      getJSON(url).then((data) => !stale && setState({ data, url, error: null }), (e) => !stale && setState((s) => ({ ...s, error: e.message }))).finally(() => (out = false));
    };
    load();
    loaders.add(load);
    const t = every && setInterval(load, every);
    return () => { stale = true; clearInterval(t); loaders.delete(load); };
  }, [url, every]);
  return [state.data, state.error];
}

// What a view shows in place of its data: "Loading…", or why there is none.
export const loading = (what, error) => (error ? `Could not load ${what}: ${error}` : "Loading…");

// A live Run's transcript over SSE: each event upserts one entry by index, so a reconnect (the browser resumes with Last-Event-ID) cannot duplicate any.
// null for no stream. Every step also tells the shell (a "step" event on the window), which flares the open Run's light; `onEnd` runs when the Run is over.
export function useStream(runId, onEnd) {
  const [state, setState] = useState({ runId, items: [] });
  if (state.runId !== runId) setState({ runId, items: [] });
  useEffect(() => {
    if (runId == null) return;
    const es = new EventSource(`/api/runs/${runId}/events`);
    es.addEventListener("item", (e) => {
      const { index, item } = JSON.parse(e.data);
      setState((s) => ({ ...s, items: Object.assign([...s.items], { [index]: item }) }));
      dispatchEvent(new Event("step"));
    });
    es.addEventListener("end", () => (es.close(), onEnd?.()));
    return () => es.close();
  }, [runId]);
  return state.runId === runId ? state.items : [];
}
