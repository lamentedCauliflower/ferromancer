// The line's one way to confirm (`run cancel` and `agent unpause`): a question in the output area and the line in a `[y/N]` state. It is asked
// by the parser's `confirm` result or by a click (the pane's cancel control, the note's unpause), and answered by the next Enter on the line: `y` POSTs, anything else
// declines. A navigation drops it (`ask(null)`, shell.jsx), so an Enter after it never answers a question about something no longer in view.
// One question at a time; asking again replaces it. There is no browser confirm().
import { useSyncExternalStore } from "react";
import { api, refresh } from "./data.js";

let asking = null; // { question, post, done, name } of the `confirm` result, or null
const listeners = new Set();
const set = (a) => ((asking = a), listeners.forEach((l) => l()));

export const ask = (confirm) => set(confirm);
export const useAsking = () => useSyncExternalStore((l) => (listeners.add(l), () => listeners.delete(l)), () => asking);

// The line's text as the answer: what to print. On `y` the POST is made and everything shown is refreshed (the Run's state, the lights), whatever came of it.
export async function answer(text) {
  const c = asking;
  set(null);
  if (!/^y$/i.test(text.trim())) return "declined";
  const r = await api(c.post, { method: "POST" }).catch((e) => ({ ok: false, status: 0, text: async () => e.message }));
  const said = r.ok ? c.done : `${c.name}: ${r.status} ${await r.text()}`.trim();
  refresh();
  return said;
}
