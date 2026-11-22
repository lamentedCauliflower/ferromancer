import { lazy, Suspense, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Theme } from "@astryxdesign/core/theme";
import { Heading } from "@astryxdesign/core/Heading";
import { Badge } from "@astryxdesign/core/Badge";
import { Button } from "@astryxdesign/core/Button";
import { Card } from "@astryxdesign/core/Card";
import { Link } from "@astryxdesign/core/Link";
import { Selector } from "@astryxdesign/core/Selector";
import { Table } from "@astryxdesign/core/Table";
import { Banner } from "@astryxdesign/core/Banner";
import { CodeBlock } from "@astryxdesign/core/CodeBlock";
import { Collapsible } from "@astryxdesign/core/Collapsible";
import { ChatComposer, ChatLayout, ChatMessage, ChatMessageBubble, ChatMessageList, ChatToolCalls } from "@astryxdesign/core/Chat";
import { Markdown } from "@astryxdesign/core/Markdown";
import { RadioList, RadioListItem } from "@astryxdesign/core/RadioList";
import { Text } from "@astryxdesign/core/Text";
import { TextArea } from "@astryxdesign/core/TextArea";
import { TextInput } from "@astryxdesign/core/TextInput";
import { Timestamp } from "@astryxdesign/core/Timestamp";
import { HStack } from "@astryxdesign/core/HStack";
import { VStack } from "@astryxdesign/core/VStack";
import { neutralTheme } from "@astryxdesign/theme-neutral/built";
import "./main.css";

// PROTOTYPE (web redesign, `npm run prototype`): a mock backend and six variants behind ?variant=, never in a normal build.
const PROTOTYPE = import.meta.env.MODE === "prototype";
if (PROTOTYPE) await import("./prototype/mock.js");
const Proto = PROTOTYPE && {
  A: lazy(() => import("./prototype/VariantLine.jsx")),
  B: lazy(() => import("./prototype/VariantFolds.jsx")),
  C: lazy(() => import("./prototype/VariantRoll.jsx")),
  D: lazy(() => import("./prototype/VariantField.jsx")),
  E: lazy(() => import("./prototype/VariantClose.jsx")),
  F: lazy(() => import("./prototype/VariantLineField.jsx")),
  Switcher: lazy(() => import("./prototype/Switcher.jsx").then((m) => ({ default: m.Switcher }))),
};

// Few routes, so no router: the server returns this page for every client path.
function useRoute() {
  const [path, setPath] = useState(location.pathname + location.search);
  useEffect(() => {
    const on = () => setPath(location.pathname + location.search);
    addEventListener("popstate", on);
    return () => removeEventListener("popstate", on);
  }, []);
  return path.split("?")[0];
}

const navigate = (to) => {
  const v = PROTOTYPE && new URLSearchParams(location.search).get("variant"); // PROTOTYPE: keep the variant across links
  if (v) { const u = new URL(to, location.origin); u.searchParams.set("variant", v); to = u.pathname + u.search; }
  history.pushState(null, "", to);
  dispatchEvent(new PopStateEvent("popstate"));
};

// A link that stays in the SPA unless the browser wants it elsewhere (new tab, etc.).
function Nav({ to, children }) {
  const go = (e) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return;
    e.preventDefault();
    navigate(to);
  };
  return <Link href={to} onClick={go}>{children}</Link>;
}

const STATES = ["starting", "running", "succeeded", "failed", "timed_out", "cancelled", "interrupted"];
const VARIANT = { running: "info", starting: "info", succeeded: "success", failed: "error", timed_out: "warning", cancelled: "neutral", interrupted: "warning" };

const duration = (r) => {
  const s = Math.round(((r.ended_at ? Date.parse(r.ended_at) : Date.now()) - Date.parse(r.started_at)) / 1000);
  return s < 60 ? `${s}s` : s < 3600 ? `${Math.floor(s / 60)}m ${s % 60}s` : `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
};

const columns = [
  { key: "id", header: "Run", renderCell: (r) => <Nav to={`/runs/${r.id}`}>#{r.id}</Nav> },
  { key: "agent", header: "Agent", renderCell: (r) => <Nav to={`/agents/${r.agent}`}>{r.agent}</Nav> },
  { key: "trigger", header: "Trigger", renderCell: (r) => r.trigger ?? "manual" },
  {
    key: "item",
    header: "Item",
    renderCell: (r) => (r.repo ? <Link href={`/gitea/${r.repo}/issues/${r.issue}`}>{r.repo}#{r.issue}</Link> : "-"),
  },
  { key: "state", header: "State", renderCell: (r) => <Badge variant={VARIANT[r.state]} label={r.state} /> },
  { key: "started_at", header: "Started", renderCell: (r) => <Timestamp value={r.started_at} format="date_time" /> },
  { key: "ended_at", header: "Ended", renderCell: (r) => (r.ended_at ? <Timestamp value={r.ended_at} format="date_time" /> : "-") },
  { key: "duration", header: "Duration", renderCell: duration },
];

function RunList() {
  const [filters, setFilters] = useState({ agent: new URLSearchParams(location.search).get("agent") ?? "", state: "", repo: "", trigger: "" });
  const [runs, setRuns] = useState([]);
  const [next, setNext] = useState(null);
  const [error, setError] = useState(null);
  const query = (before) => {
    const q = new URLSearchParams(Object.entries(filters).filter(([, v]) => v));
    if (before) q.set("before", before);
    return fetch(`/api/runs?${q}`).then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status}`))));
  };
  // A new filter starts over; the previous request is dropped if it has not answered yet.
  useEffect(() => {
    let stale = false;
    query().then(
      (p) => !stale && (setRuns(p.runs), setNext(p.next), setError(null)),
      (e) => !stale && setError(e.message),
    );
    return () => { stale = true; };
  }, [filters]);
  const set = (k) => (v) => setFilters((f) => ({ ...f, [k]: v ?? "" }));
  const options = (xs) => xs.map((value) => ({ value }));
  return (
    <VStack gap={4} padding={4}>
      <Heading level={1}>Runs</Heading>
      <HStack gap={3}>
        <TextInput label="Agent" value={filters.agent} onChange={set("agent")} />
        <TextInput label="Repository" value={filters.repo} onChange={set("repo")} placeholder="org/name" />
        <Selector label="State" hasClear value={filters.state || null} onChange={set("state")} options={options(STATES)} />
        <Selector label="Trigger" hasClear value={filters.trigger || null} onChange={set("trigger")} options={options(["issue", "review", "rework"])} />
      </HStack>
      {error && <Banner status="error" title={`Could not load Runs: ${error}`} />}
      <Table data={runs} columns={columns} idKey="id" />
      {next && <Button label="Load more" onClick={() => query(next).then((p) => (setRuns((rs) => [...rs, ...p.runs]), setNext(p.next)))} />}
    </VStack>
  );
}

const usd = (x) => `$${x.toFixed(4)}`;

function Health({ agent }) {
  return (
    <HStack gap={2}>
      <Badge variant={agent.healthy ? "success" : "error"} label={agent.healthy ? "healthy" : "unhealthy"} />
      {agent.paused && <Badge variant="warning" label="paused" />}
    </HStack>
  );
}

function AgentList() {
  const [agents, setAgents] = useState([]);
  const [error, setError] = useState(null);
  useEffect(() => {
    fetch("/api/agents").then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status}`)))).then(setAgents, (e) => setError(e.message));
  }, []);
  const agentColumns = [
    { key: "name", header: "Agent", renderCell: (a) => <Nav to={`/agents/${a.name}`}>{a.name}</Nav> },
    { key: "role", header: "Role" },
    { key: "description", header: "Description" },
    { key: "reports_to", header: "Reports to", renderCell: (a) => a.reports_to ?? "-" },
    { key: "health", header: "Health", renderCell: (a) => <Health agent={a} /> },
  ];
  return (
    <VStack gap={4} padding={4}>
      <Heading level={1}>Agents</Heading>
      {error && <Banner status="error" title={`Could not load Agents: ${error}`} />}
      <Table data={agents} columns={agentColumns} idKey="name" />
    </VStack>
  );
}

function AgentDetail({ name }) {
  const [agent, setAgent] = useState(null);
  const [error, setError] = useState(null);
  const [unpauseError, setUnpauseError] = useState(null);
  const load = () =>
    fetch(`/api/agents/${encodeURIComponent(name)}`)
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(r.status === 404 ? "no such Agent" : `${r.status}`))))
      .then(setAgent, (e) => setError(e.message));
  useEffect(() => { load(); }, [name]);
  // A 409 means it was not paused any more (someone else unpaused, or the day turned): the reload shows how it stands.
  const unpause = () => {
    if (!confirm(`Unpause ${name}? Its Runnable items start at the next sweep, and it may spend up to its daily cost cap again from now.`)) return;
    fetch(`/api/agents/${encodeURIComponent(name)}/unpause`, { method: "POST" })
      .then((r) => (r.ok || r.status === 409 ? setUnpauseError(null) : failure(r)))
      .catch((e) => setUnpauseError(e.message))
      .finally(load);
  };
  const cap = agent?.limits.daily_cost_cap;
  return (
    <VStack gap={4} padding={4}>
      <Heading level={1}>{name}</Heading>
      <Nav to="/agents">All Agents</Nav>
      {error && <Banner status="error" title={`Could not load Agent: ${error}`} />}
      {agent && (
        <>
          {!agent.healthy && <Banner status="error" title={`Unhealthy: ${agent.reason}`} />}
          {agent.paused && <Banner status="warning" title={`Paused until ${agent.paused_until}`} />}
          {unpauseError && <Banner status="error" title={`Could not unpause: ${unpauseError}`} />}
          {agent.paused && <Button label="Unpause" variant="secondary" onClick={unpause} />}
          <VStack gap={1}>
            <Text>Role: {agent.role}</Text>
            <Text>Description: {agent.description}</Text>
            <Text>Reports to: {agent.reports_to ? <Nav to={`/agents/${agent.reports_to}`}>{agent.reports_to}</Nav> : "-"}</Text>
            <Text>Model: {agent.model}</Text>
            <Text>Chatable: {agent.chatable ? "yes" : "no"}</Text>
            <HStack gap={2}><Text>Health:</Text><Health agent={agent} /></HStack>
            <Text>Daily cost cap: {cap == null ? "none" : usd(cap)}</Text>
            <Text>Run timeout: {agent.limits.run_timeout} s</Text>
            <Text>Concurrent Runs: {agent.limits.max_concurrent_runs ?? "no cap of its own"}</Text>
            <Text>Spent today (UTC): {usd(agent.spent_today)}{cap == null ? "" : ` of ${usd(cap)}`}</Text>
            {cap != null && agent.cap_spent !== agent.spent_today && <Text>Counted toward the cap (since the last unpause): {usd(agent.cap_spent)}</Text>}
            <Text>Paused until: {agent.paused_until ? <Timestamp value={agent.paused_until} format="date_time" /> : "-"}</Text>
            <Text>Last unpause: {agent.last_unpause ? <>{agent.last_unpause.by}, <Timestamp value={agent.last_unpause.at} format="date_time" /></> : "-"}</Text>
          </VStack>
          <Heading level={2}>Recent Runs</Heading>
          <Table data={agent.runs} columns={columns} idKey="id" />
          <Nav to={`/?agent=${encodeURIComponent(name)}`}>All Runs of {name}</Nav>
          {agent.chatable && <MemoryEditor name={name} />}
        </>
      )}
    </VStack>
  );
}

// Unix seconds as the API's `last_change.at` has them, UTC like the rest of the API's times.
const when = (at) => `${new Date(at * 1000).toISOString().slice(0, 16).replace("T", " ")} UTC`;
// The cap is in bytes of UTF-8, as the backend counts it, not in characters.
const bytes = (s) => new TextEncoder().encode(s).length;

// Chat Memory (tickets 57, 58): the whole file as Markdown, saved as it stands. The cap is the backend's (a 413 carrying its message) and
// this editor's (the counter and a disabled Save), so an over-long one is never sent; the last change says which Conversation wrote it, or
// that the Operator did, so a wrong note can be found and removed where it came from.
function MemoryEditor({ name }) {
  const [memory, setMemory] = useState(null);
  const [text, setText] = useState("");
  const [error, setError] = useState(null);
  const load = () =>
    fetch(`/api/agents/${encodeURIComponent(name)}/memory`)
      .then((r) => (r.ok ? r.json() : failure(r)))
      .then((m) => (setMemory(m), setText(m.content)), (e) => setError(e.message));
  useEffect(() => { load(); }, [name]);
  const size = bytes(text);
  const over = memory != null && size > memory.max_bytes;
  const save = () =>
    fetch(`/api/agents/${encodeURIComponent(name)}/memory`, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ content: text }) })
      .then((r) => (r.ok ? load() : failure(r)))
      .then(() => setError(null), (e) => setError(e.message));
  const last = memory?.last_change;
  return (
    <VStack gap={3}>
      <Heading level={2}>Chat Memory</Heading>
      {error && <Banner status="error" title={`Could not load or save Chat Memory: ${error}`} />}
      {memory && (
        <>
          {last ? (
            <HStack gap={2}>
              <Text>Last changed: {when(last.at)}</Text>
              {last.conversation != null ? (
                <Text>in <Nav to={`/chat/${last.conversation}`}>Conversation #{last.conversation}</Nav></Text>
              ) : (
                <Text>by the Operator{last.actor ? ` (${last.actor})` : ""}</Text>
              )}
            </HStack>
          ) : (
            <Text>Never changed.</Text>
          )}
          <TextArea
            label="Chat Memory (Markdown)"
            rows={12}
            value={text}
            onChange={setText}
            status={over ? { type: "error", message: "Over the cap: shorten it. Nothing over the cap is saved." } : undefined}
          />
          <HStack gap={3}>
            <Text>{size} / {memory.max_bytes} bytes</Text>
            <Button label="Save" isDisabled={over} onClick={save} />
          </HStack>
        </>
      )}
    </VStack>
  );
}

function Step({ item }) {
  if (item.type === "message") {
    return (
      <VStack gap={1}>
        <Text weight="bold">{item.role}</Text>
        <Text as="div" style={{ whiteSpace: "pre-wrap" }}>{item.text}</Text>
      </VStack>
    );
  }
  return (
    <Collapsible defaultIsOpen={false} trigger={<HStack gap={2}><Text weight="bold">{item.name}</Text>{item.is_error && <Badge variant="error" label="error" />}</HStack>}>
      <VStack gap={2}>
        <CodeBlock code={JSON.stringify(item.args, null, 2)} language="json" title="Arguments" />
        {item.result != null && <CodeBlock code={item.result} title="Result" />}
      </VStack>
    </Collapsible>
  );
}

function RunDetail({ id }) {
  const [run, setRun] = useState(null);
  const [error, setError] = useState(null);
  const [live, setLive] = useState([]);
  const [cancelError, setCancelError] = useState(null);
  const load = () =>
    fetch(`/api/runs/${id}`)
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(r.status === 404 ? "no such Run" : `${r.status}`))))
      .then(setRun, (e) => setError(e.message));
  useEffect(() => { load(); }, [id]);
  // While the Run is live its transcript comes over SSE: each event upserts one entry by index, so a reconnect
  // (the browser resumes with Last-Event-ID) cannot duplicate any. At the end the finished view replaces it.
  const running = run?.state === "starting" || run?.state === "running";
  useEffect(() => {
    if (!running) return;
    setLive([]);
    const es = new EventSource(`/api/runs/${id}/events`);
    es.addEventListener("item", (e) => {
      const { index, item } = JSON.parse(e.data);
      setLive((xs) => Object.assign([...xs], { [index]: item }));
    });
    es.addEventListener("end", () => (es.close(), load()));
    return () => es.close();
  }, [id, running]);
  // The answer comes once the Run is recorded as cancelled (202: still stopping), so the reload shows the new state; a 409 means it ended first, and the reload shows how.
  const cancel = () => {
    if (!confirm(`Cancel Run #${id}? Its processes are stopped and it cannot be resumed.`)) return;
    fetch(`/api/runs/${id}/cancel`, { method: "POST" })
      .then((r) => (r.ok || r.status === 409 ? setCancelError(null) : failure(r)))
      .catch((e) => setCancelError(e.message))
      .finally(load);
  };
  return (
    <VStack gap={4} padding={4}>
      <Heading level={1}>Run #{id}</Heading>
      <Nav to="/">All Runs</Nav>
      {error && <Banner status="error" title={`Could not load Run: ${error}`} />}
      {cancelError && <Banner status="error" title={`Could not cancel: ${cancelError}`} />}
      {run && (
        <>
          {running && <Button label="Cancel Run" variant="secondary" onClick={cancel} />}
          <VStack gap={1}>
            <Text>Agent: {run.agent}</Text>
            <HStack gap={2}><Text>State:</Text><Badge variant={VARIANT[run.state]} label={run.state} /></HStack>
            <Text>Trigger: {run.trigger ?? "manual"}</Text>
            <Text>Item: {run.item_url ? <Link href={run.item_url}>{run.repo}#{run.issue}</Link> : "-"}</Text>
            <Text>Started: <Timestamp value={run.started_at} format="date_time" /></Text>
            <Text>Ended: {run.ended_at ? <Timestamp value={run.ended_at} format="date_time" /> : "-"}</Text>
            <Text>Duration: {duration(run)}</Text>
            <Text>Exit reason: {run.exit_reason ?? "-"}</Text>
            <Text>Tokens: {run.tokens ?? "-"}</Text>
            <Text>Cost: {run.cost == null ? "-" : `$${run.cost.toFixed(4)}`}</Text>
          </VStack>
          {run.transcript_expired && <Banner status="warning" title={`Transcript expired after ${run.retention_days} days. The summary above is kept.`} />}
          {(running ? live : run.transcript)?.map((item, i) => <Step key={i} item={item} />)}
        </>
      )}
    </VStack>
  );
}

const failure = (r) => r.text().then((t) => Promise.reject(new Error(`${r.status} ${t}`)));

// Only chatable Agents are offered; starting a Conversation opens it. Below them, every Conversation the Operator has had, the most recently
// used first (ticket 54): its title is the first message, and opening one shows its history.
function ChatStart() {
  const [agents, setAgents] = useState([]);
  const [conversations, setConversations] = useState([]);
  const [error, setError] = useState(null);
  useEffect(() => {
    fetch("/api/agents").then((r) => (r.ok ? r.json() : failure(r))).then((as) => setAgents(as.filter((a) => a.chatable)), (e) => setError(e.message));
    fetch("/api/conversations").then((r) => (r.ok ? r.json() : failure(r))).then(setConversations, (e) => setError(e.message));
  }, []);
  const start = (agent) =>
    fetch("/api/conversations", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ agent }) })
      .then((r) => (r.ok ? r.json() : failure(r)))
      .then((c) => navigate(`/chat/${c.id}`), (e) => setError(e.message));
  const chatColumns = [
    { key: "name", header: "Agent", renderCell: (a) => <Nav to={`/agents/${a.name}`}>{a.name}</Nav> },
    { key: "description", header: "Description" },
    { key: "health", header: "Health", renderCell: (a) => <Health agent={a} /> },
    { key: "chat", header: "", renderCell: (a) => <Button label="New Conversation" onClick={() => start(a.name)} /> },
  ];
  const conversationColumns = [
    { key: "agent", header: "Agent", renderCell: (c) => <Nav to={`/agents/${c.agent}`}>{c.agent}</Nav> },
    { key: "title", header: "Conversation", renderCell: (c) => <Nav to={`/chat/${c.id}`}>{c.title ?? "(no messages yet)"}</Nav> },
    { key: "updated_at", header: "Last activity", renderCell: (c) => <Timestamp value={c.updated_at} format="date_time" /> },
  ];
  return (
    <VStack gap={4} padding={4}>
      <Heading level={1}>Chat</Heading>
      {error && <Banner status="error" title={`Could not start a Conversation: ${error}`} />}
      <Table data={agents} columns={chatColumns} idKey="name" />
      <Heading level={2}>Conversations</Heading>
      <Table data={conversations} columns={conversationColumns} idKey="id" />
    </VStack>
  );
}

const shown = (a) => (a.cancelled ? "Cancelled" : a.confirmed != null ? (a.confirmed ? "Yes" : "No") : a.value);

// A question the Agent asked (`ask_operator`). The answer is Pi's own response fields: `value` (a choice's option or free text),
// `confirmed`, or `cancelled`. It shows read-only once answered, whether the stream says so or our POST did (the stream then
// agrees); a 409 means someone else answered first or the Run is over, and the stream already carries the answer if there is one.
function QuestionCard({ item, conversation }) {
  const [value, setValue] = useState("");
  const [sent, setSent] = useState(null);
  const [taken, setTaken] = useState(false);
  const [error, setError] = useState(null);
  const answer = item.answer ?? sent;
  const submit = (body) =>
    fetch(`/api/conversations/${conversation}/questions/${encodeURIComponent(item.id)}/answer`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) })
      .then((r) => (r.status === 204 ? setSent(body) : r.status === 409 ? setTaken(true) : failure(r)))
      .catch((e) => setError(e.message));
  return (
    <ChatMessage sender="assistant">
      <Card maxWidth={480}>
        <VStack gap={3}>
          <Text weight="bold">{item.title}</Text>
          {answer ? (
            <Text>Answer: {shown(answer)}</Text>
          ) : (
            <>
              {taken && <Banner status="warning" title="Already answered" />}
              {error && <Banner status="error" title={`Could not answer: ${error}`} />}
              {item.kind === "choice" && (
                <RadioList label={item.title} isLabelHidden value={value} onChange={setValue} isDisabled={taken}>
                  {item.options.map((o) => <RadioListItem key={o} label={o} value={o} />)}
                </RadioList>
              )}
              {item.kind === "text" && <TextArea label={item.title} isLabelHidden value={value} onChange={setValue} isDisabled={taken} />}
              <HStack gap={2}>
                {item.kind === "confirm" ? (
                  <>
                    <Button label="Yes" isDisabled={taken} onClick={() => submit({ confirmed: true })} />
                    <Button label="No" isDisabled={taken} onClick={() => submit({ confirmed: false })} />
                  </>
                ) : (
                  <Button label="Answer" isDisabled={taken || value === ""} onClick={() => submit({ value })} />
                )}
                <Button label="Cancel" variant="secondary" isDisabled={taken} onClick={() => submit({ cancelled: true })} />
              </HStack>
            </>
          )}
        </VStack>
      </Card>
    </ChatMessage>
  );
}

// One entry of a Chat Run's transcript: the Operator's message, the Agent's (Markdown, as it arrives), a question, or a tool call with its status.
function ChatItem({ item, conversation }) {
  if (item.type === "question") return <QuestionCard item={item} conversation={conversation} />;
  if (item.type === "message") {
    const user = item.role === "user";
    return (
      <ChatMessage sender={user ? "user" : "assistant"}>
        <ChatMessageBubble variant={user ? "filled" : "ghost"}>{user ? item.text : <Markdown>{item.text}</Markdown>}</ChatMessageBubble>
      </ChatMessage>
    );
  }
  // A Chat Memory change (the `memory` tool) is a step of its own, not one more tool call: the memory becomes part of every later Chat
  // Run's prompt, so it must be visible (ticket 58). ponytail: the outcome, not the new memory itself, which the Agent page shows in full.
  if (item.name === "memory") {
    return (
      <ChatMessage sender="assistant">
        <ChatMessageBubble variant="ghost">
          <VStack gap={1}>
            <Badge variant={item.is_error ? "error" : "info"} label={item.is_error ? "Chat Memory not saved" : "Chat Memory updated"} />
            <Text>{item.result ?? "..."}</Text>
          </VStack>
        </ChatMessageBubble>
      </ChatMessage>
    );
  }
  const call = {
    key: item.id,
    name: item.name,
    target: item.args?.command ?? JSON.stringify(item.args),
    status: item.result == null ? "running" : item.is_error ? "error" : "complete",
    resultDetail: item.result != null && <CodeBlock code={item.result} title="Result" />,
  };
  return (
    <ChatMessage sender="assistant">
      <ChatMessageBubble variant="ghost"><ChatToolCalls calls={[call]} /></ChatMessageBubble>
    </ChatMessage>
  );
}

// The reply streams from the Chat Run's events (the Run page's stream): each message goes to the Run, which stays up between
// them, so the stream is opened once per Run. The history of earlier Runs (and of before this page was opened) comes from
// `GET /api/conversations/{id}`, which parses the Conversation's session file; both render as the same items.
function Conversation({ id }) {
  const [run, setRun] = useState(null);
  const [history, setHistory] = useState([]);
  const [turns, setTurns] = useState({}); // Run id to its transcript
  const [error, setError] = useState(null);
  const [loadError, setLoadError] = useState(null);
  // After a reload the Run is not known either, but the Conversation names its live one, whose stream replays it from its start.
  // The history stops where that Run began (`GET /api/conversations/{id}` copies the session file out when the Run starts), so nothing shows twice.
  useEffect(() => {
    fetch(`/api/conversations/${id}`)
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(r.status === 404 ? "no such Conversation" : `${r.status}`))))
      .then((c) => (setHistory(c.history ?? []), setRun((r) => r ?? c.run), setLoadError(null)), (e) => setLoadError(e.message));
  }, [id]);
  useEffect(() => {
    if (run == null) return;
    const es = new EventSource(`/api/runs/${run}/events`);
    es.addEventListener("item", (e) => {
      const { index, item } = JSON.parse(e.data);
      setTurns((ts) => ({ ...ts, [run]: Object.assign([...(ts[run] ?? [])], { [index]: item }) }));
    });
    es.addEventListener("end", () => es.close());
    return () => es.close();
  }, [run]);
  const send = (text) =>
    fetch(`/api/conversations/${id}/messages`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ text }) })
      .then((r) => (r.ok ? r.json() : failure(r)))
      .then((m) => (setError(null), setRun(m.run)), (e) => setError(e.message));
  return (
    <VStack gap={2} padding={4}>
      <Heading level={1}>Conversation #{id}</Heading>
      <Nav to="/chat">All chatable Agents</Nav>
      {error && <Banner status="error" title={`Could not send: ${error}`} />}
      {loadError && <Banner status="error" title={`Could not load the Conversation: ${loadError}`} />}
      <ChatLayout composer={<ChatComposer onSubmit={send} />}>
        <ChatMessageList>
          {history.map((item, i) => <ChatItem key={`history-${i}`} item={item} conversation={id} />)}
          {Object.values(turns).flatMap((items) => items).map((item, i) => <ChatItem key={i} item={item} conversation={id} />)}
        </ChatMessageList>
      </ChatLayout>
    </VStack>
  );
}

// Ends this Ferro's session only; Gitea has its own, so its sign-out is offered after.
function SignedOut() {
  return (
    <VStack gap={3} padding={4}>
      <Heading level={1}>Signed out</Heading>
      <Link href="/gitea/user/logout">Sign out of Gitea too</Link>
      <Link href="/auth/login">Sign in again</Link>
    </VStack>
  );
}

// Escalations (ticket 45): how many open items are assigned to the Operator, counted by the API as it. The items themselves are listed in
// Gitea, so each figure links to its assigned-to-me view there.
function Escalations() {
  const [counts, setCounts] = useState(null);
  useEffect(() => {
    fetch("/api/escalations").then((r) => (r.ok ? r.json() : Promise.reject(new Error(`${r.status}`)))).then(setCounts, () => {});
  }, []);
  return counts && (
    <HStack gap={3}>
      <Link href="/gitea/issues?type=assigned&state=open">Escalated issues: {counts.issues}</Link>
      <Link href="/gitea/pulls?type=assigned&state=open">Escalated pull requests: {counts.pulls}</Link>
    </HStack>
  );
}

function App() {
  const path = useRoute();
  const [out, setOut] = useState(false);
  const run = path.match(/^\/runs\/(\d+)\/?$/);
  const agent = path.match(/^\/agents\/([^/]+)\/?$/);
  const chat = path.match(/^\/chat\/(\d+)\/?$/);
  const signOut = () => fetch("/auth/logout", { method: "POST" }).then((r) => r.ok && setOut(true));
  const variant = PROTOTYPE && (new URLSearchParams(location.search).get("variant") ?? "A");
  if (PROTOTYPE && variant !== "current") {
    const V = Proto[variant] ?? Proto.A;
    return (
      <Theme theme={neutralTheme}>
        <Suspense fallback={null}><V path={path} key={variant} /><Proto.Switcher current={variant} /></Suspense>
      </Theme>
    );
  }
  return (
    <Theme theme={neutralTheme}>
      {out ? (
        <SignedOut />
      ) : (
        <>
          <HStack padding={4} justify="between">
            <HStack gap={4}><Nav to="/">Runs</Nav><Nav to="/agents">Agents</Nav><Nav to="/chat">Chat</Nav><Escalations /></HStack>
            <Button label="Sign out" onClick={signOut} />
          </HStack>
          {run ? <RunDetail id={run[1]} /> : chat ? <Conversation key={chat[1]} id={chat[1]} /> : /^\/chat\/?$/.test(path) ? <ChatStart /> : agent ? <AgentDetail name={decodeURIComponent(agent[1])} /> : /^\/agents\/?$/.test(path) ? <AgentList /> : <RunList />}
        </>
      )}
      {PROTOTYPE && <Suspense fallback={null}><Proto.Switcher current="current" /></Suspense>}
    </Theme>
  );
}

createRoot(document.getElementById("root")).render(<App />);
