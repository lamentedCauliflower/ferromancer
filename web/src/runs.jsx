// The Task Run list (`runs`): what the URL's query filters it by, 60 a page, newest first. The query is the command's flags (`runsLink` in line.js).
import { click, loading, useJSON } from "./data.js";
import { ITEM, runsLink } from "./line.js";

export const duration = (r) => {
  const s = Math.round(((r.ended_at ? Date.parse(r.ended_at) : Date.now()) - Date.parse(r.started_at)) / 1000);
  return s < 60 ? `${s}s` : s < 3600 ? `${Math.floor(s / 60)}m ${s % 60}s` : `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
};

// The API's query for a URL's: the item is its repository and issue, and only Task Runs are asked for, since a Chat Run is shown as its Conversation.
export function runsApi(search) {
  const f = Object.fromEntries(new URLSearchParams(search));
  const q = new URLSearchParams({ task: "true", limit: 60 });
  for (const k of ["agent", "state", "repo", "trigger", "before"]) if (f[k]) q.set(k, f[k]);
  const item = f.item?.match(ITEM);
  if (item) (q.set("repo", item[1]), q.set("issue", item[2]));
  return `/api/runs?${q}`;
}

// What the list is filtered by, in words.
const heading = (f) => {
  const by = [f.agent && `by ${f.agent}`, f.state && `in state ${f.state}`, f.repo && `in ${f.repo}`, f.trigger && `triggered by ${f.trigger}`, f.item && `on ${f.item}`, f.before && `older than #${f.before}`].filter(Boolean);
  return ["Task Runs", ...(by.length ? [by.join(", ")] : [])].join(" ");
};

export function RunsView({ search }) {
  const f = Object.fromEntries(new URLSearchParams(search));
  const [page, error] = useJSON(runsApi(search));
  const more = page?.next && runsLink({ ...f, before: page.next });
  return (
    <section className="runs">
      <h1>{heading(f)}</h1>
      {!page ? <p>{loading("Task Runs", error)}</p> : !page.runs.length ? <p>No Task Runs.</p> : page.runs.map((r) => (
        <a key={r.id} href={`/runs/${r.id}`} onClick={click(`/runs/${r.id}`)} className={`run s-${r.state}`}>
          <span className="id">{r.id}</span>
          <span className="agent">{r.agent}</span>
          <span className="item">{r.repo ? `${r.repo}#${r.issue}` : "-"}</span>
          <span className={`state ${r.state}`}>{r.state.replace("_", " ")}</span>
          <span className="duration">{duration(r)}</span>
        </a>
      ))}
      {more && <a className="older" href={more.to} onClick={click(more.to)}>… older: {more.command}</a>}
    </section>
  );
}
