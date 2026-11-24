// The commands run before, for ↑/↓ on the line: the last 200, never the same one twice running, kept in the browser's local storage across reloads.
// Where storage is unavailable (denied, full, private mode) they are kept in memory alone, for as long as the page lives.
const KEY = "ferro.history", MAX = 200;

let entries = (() => {
  try {
    const h = JSON.parse(localStorage.getItem(KEY));
    return Array.isArray(h) ? h.slice(-MAX) : [];
  } catch { return []; }
})();

export const past = () => entries;

export function remember(command) {
  if (entries.at(-1) === command) return;
  entries = [...entries, command].slice(-MAX);
  try { localStorage.setItem(KEY, JSON.stringify(entries)); } catch { /* memory alone */ }
}
