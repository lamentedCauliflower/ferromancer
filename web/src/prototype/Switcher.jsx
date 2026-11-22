// PROTOTYPE, throw away: the floating bar that flips between redesign variants (?variant=), with ← and → as well.
import { useEffect } from "react";

// The Operator picked A and D; F merges them. B, C and E still open by URL (?variant=B).
export const VARIANTS = [
  ["current", "today's UI"],
  ["A", "One line"],
  ["D", "Night field"],
  ["F", "Line over the field"],
];
const OTHERS = { B: "Folds", C: "Thermal roll", E: "Close-up" };

export function Switcher({ current }) {
  const i = Math.max(0, VARIANTS.findIndex(([k]) => k === current));
  const label = OTHERS[current] ? `${current} (${OTHERS[current]})` : `${VARIANTS[i][0]} (${VARIANTS[i][1]})`;
  const to = (d) => {
    const q = new URLSearchParams(location.search);
    q.set("variant", VARIANTS[(i + d + VARIANTS.length) % VARIANTS.length][0]);
    history.replaceState(null, "", `${location.pathname}?${q}`);
    dispatchEvent(new PopStateEvent("popstate"));
  };
  useEffect(() => {
    const on = (e) => {
      if (e.target.closest?.("input, textarea, [contenteditable]")) return;
      if (e.key === "ArrowLeft") to(-1);
      if (e.key === "ArrowRight") to(1);
    };
    addEventListener("keydown", on);
    return () => removeEventListener("keydown", on);
  });
  const btn = { all: "unset", cursor: "pointer", padding: "0 10px", fontSize: 18 };
  return (
    <div style={{ position: "fixed", bottom: 14, left: "50%", transform: "translateX(-50%)", zIndex: 9999, display: "flex", alignItems: "center", gap: 6, padding: "6px 8px", borderRadius: 999, background: "#ff2bd6", color: "#000", font: "600 13px/1.2 system-ui, sans-serif", boxShadow: "0 4px 18px rgba(0,0,0,.35)" }}>
      <button style={btn} onClick={() => to(-1)} aria-label="Previous variant">←</button>
      <span>PROTOTYPE · {label}</span>
      <button style={btn} onClick={() => to(1)} aria-label="Next variant">→</button>
    </div>
  );
}
