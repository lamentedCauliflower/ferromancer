// The home note (`home`): who is working on what and for how long, then what needs the Operator, and the `agents` list. What each Agent needs of the Operator
// (`needOf`) also labels its light (shell.jsx). Both views read what the shell polls every 5 s (`ferro`), so they never poll on their own.
import { ask } from "./confirm.js";
import { click, loading } from "./data.js";
import { live, unpauseConfirm } from "./line.js";
import { utc } from "./agent.jsx";
import { duration } from "./runs.jsx";

// Lit while the Agent has a live Run, dim when idle, a ring when paused, clay red when unhealthy.
export const stateOf = (a, runs) => (!a.healthy ? "broken" : a.paused ? "paused" : runs.some((r) => r.agent === a.name && live(r)) ? "working" : "idle");
// What the Agent needs of the Operator, by precedence: broken, then paused, then an open question.
export const needOf = (a, asks) => (!a.healthy ? "broken" : a.paused ? "paused" : asks.some((q) => q.agent === a.name) ? "asks you" : null);

const To = ({ to, children }) => <a href={to} onClick={click(to)}>{children}</a>;
const count = (n, what) => `${n} ${what}${n === 1 ? "" : "s"}`;
export const ISSUES = "/gitea/issues?type=assigned&state=open", PULLS = "/gitea/pulls?type=assigned&state=open";

// The open items assigned to the Operator, counted by the API, each a link to Gitea's assigned-to-me view (which lists them: the UI does not).
export const Escalations = ({ esc }) => <><a href={ISSUES}>{count(esc.issues, "issue")}</a> · <a href={PULLS}>{count(esc.pulls, "pull request")}</a></>;

export function Home({ ferro: { agents, runs, asks, esc, escError, error } }) {
  if (!agents || !runs || !asks) return <section className="runs note home"><p>{loading("the home note", error)}</p></section>;
  const going = runs.filter(live), paused = agents.filter((a) => a.paused), sick = agents.filter((a) => !a.healthy);
  const escalated = esc && esc.issues + esc.pulls > 0;
  return (
    <section className="runs note home">
      {going.length ? going.map((r) => (
        <p key={r.id}>
          <To to={`/agents/${r.agent}`}>{r.agent}</To> {r.conversation != null ? <>has <To to={`/chat/${r.conversation}`}>a Conversation</To> open with you</> : <>is on <To to={`/runs/${r.id}`}>{r.repo}#{r.issue}</To></>}, {duration(r)} in.
        </p>
      )) : <p>No Task Run is going, and nobody is talking with you.</p>}
      {asks.map((q) => <p key={`${q.run}/${q.id}`} className="bad"><To to={`/agents/${q.agent}`}>{q.agent}</To> asks you: <To to={`/chat/${q.conversation}`}>{q.title}</To></p>)}
      {paused.map((a) => <p key={a.name} className="bad"><To to={`/agents/${a.name}`}>{a.name}</To> is paused until {utc(a.paused_until)}. Type <button onClick={() => ask(unpauseConfirm(a.name))}>agent unpause {a.name}</button>.</p>)}
      {sick.map((a) => <p key={a.name} className="bad"><To to={`/agents/${a.name}`}>{a.name}</To> is broken: {a.reason}.</p>)}
      {escalated && <p className="bad"><a href={ISSUES}>{count(esc.issues, "issue")}</a> and <a href={PULLS}>{count(esc.pulls, "pull request")}</a> are assigned to you in Gitea.</p>}
      {!asks.length && !paused.length && !sick.length && !escalated && (esc || escError) && <p>Nothing needs you.</p>}
    </section>
  );
}

// `agents`: every Agent, its Title (or Role), its Role, and whether it is working, idle or needs the Operator.
export function AgentsView({ ferro: { agents, runs, asks, error } }) {
  return (
    <section className="runs agents">
      <h1>Agents</h1>
      {!agents || !runs || !asks ? <p>{loading("Agents", error)}</p> : agents.map((a) => (
        <a key={a.name} href={`/agents/${a.name}`} onClick={click(`/agents/${a.name}`)} className="run">
          <span className="agent">{a.name}</span>
          <span className="item">{a.title ?? a.role}</span>
          <span className="role">{a.role}</span>
          <span className={needOf(a, asks) ? "need" : ""}>{needOf(a, asks) ?? stateOf(a, runs)}</span>
        </a>
      ))}
    </section>
  );
}
