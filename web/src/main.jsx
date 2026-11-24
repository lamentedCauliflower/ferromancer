import { useEffect, useState } from "react";
import { ChatsView } from "./chats.jsx";
import { cached, click, failure, getJSON, route } from "./data.js";
import { Conversation, TaskRun } from "./pane.jsx";
import { RunsView, duration } from "./runs.jsx";
import { Shell } from "./shell.jsx";
import { createRoot } from "react-dom/client";
import { Theme } from "@astryxdesign/core/theme";
import { Heading } from "@astryxdesign/core/Heading";
import { Badge } from "@astryxdesign/core/Badge";
import { Button } from "@astryxdesign/core/Button";
import { Link } from "@astryxdesign/core/Link";
import { Table } from "@astryxdesign/core/Table";
import { Banner } from "@astryxdesign/core/Banner";
import { Text } from "@astryxdesign/core/Text";
import { TextArea } from "@astryxdesign/core/TextArea";
import { Timestamp } from "@astryxdesign/core/Timestamp";
import { HStack } from "@astryxdesign/core/HStack";
import { VStack } from "@astryxdesign/core/VStack";
import { neutralTheme } from "@astryxdesign/theme-neutral/built";
import "./main.css";

// A link that stays in the SPA unless the browser wants it elsewhere (new tab, etc.).
function Nav({ to, children }) {
  return <Link href={to} onClick={click(to)}>{children}</Link>;
}

const VARIANT = { running: "info", starting: "info", succeeded: "success", failed: "error", timed_out: "warning", cancelled: "neutral", interrupted: "warning" };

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
  const [agents, setAgents] = useState(() => cached("/api/agents") ?? []);
  const [error, setError] = useState(null);
  useEffect(() => {
    getJSON("/api/agents").then(setAgents, (e) => setError(e.message));
  }, []);
  const agentColumns = [
    { key: "name", header: "Agent", renderCell: (a) => <Nav to={`/agents/${a.name}`}>{a.name}</Nav> },
    { key: "title", header: "Title", renderCell: (a) => a.title ?? a.role },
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
  const url = `/api/agents/${encodeURIComponent(name)}`;
  const [agent, setAgent] = useState(() => cached(url));
  const [error, setError] = useState(null);
  const [unpauseError, setUnpauseError] = useState(null);
  const load = () => getJSON(url).then(setAgent, (e) => setError(e.status === 404 ? "no such Agent" : e.message));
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
  const url = `/api/agents/${encodeURIComponent(name)}/memory`;
  const [memory, setMemory] = useState(() => cached(url));
  const [text, setText] = useState(() => cached(url)?.content ?? "");
  const [error, setError] = useState(null);
  const load = () => getJSON(url).then((m) => (setMemory(m), setText(m.content)), (e) => setError(e.message));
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
  const [counts, setCounts] = useState(() => cached("/api/escalations"));
  useEffect(() => {
    getJSON("/api/escalations").then(setCounts, () => {});
  }, []);
  return counts && (
    <HStack gap={3}>
      <Link href="/gitea/issues?type=assigned&state=open">Escalated issues: {counts.issues}</Link>
      <Link href="/gitea/pulls?type=assigned&state=open">Escalated pull requests: {counts.pulls}</Link>
    </HStack>
  );
}

// Today's views, drawn in the shell's answer area while their replacements are built (ticket command-line-ui/02). Dark, to sit on the field.
function OldViews({ at }) {
  const [out, setOut] = useState(false);
  const r = route(at.split("?")[0]);
  const signOut = () => fetch("/auth/logout", { method: "POST" }).then((r) => r.ok && setOut(true));
  if (r.view === "run" && !out) return <TaskRun key={r.id} id={r.id} />; // the pane has its own look, not the design system's
  if (r.view === "chat" && !out) return <Conversation key={r.id} id={r.id} />;
  return (
    <Theme theme={neutralTheme} mode="dark">
      {out ? (
        <SignedOut />
      ) : (
        <>
          <HStack padding={4} justify="between">
            <HStack gap={4}><Nav to="/">Runs</Nav><Nav to="/agents">Agents</Nav><Nav to="/chat">Chat</Nav><Escalations /></HStack>
            <Button label="Sign out" onClick={signOut} />
          </HStack>
          {r.view === "chats" ? <ChatsView search={at.split("?")[1] ?? ""} /> : r.view === "agent" ? <AgentDetail key={r.id} name={r.id} /> : r.view === "agents" ? <AgentList /> : <RunsView search={at.split("?")[1] ?? ""} />}
        </>
      )}
    </Theme>
  );
}

createRoot(document.getElementById("root")).render(<Shell>{(at) => <OldViews at={at} />}</Shell>);
