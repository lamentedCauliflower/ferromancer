import { useEffect, useState } from "react";
import { AgentNote } from "./agent.jsx";
import { ChatsView } from "./chats.jsx";
import { cached, click, getJSON, route } from "./data.js";
import { Conversation, TaskRun } from "./pane.jsx";
import { RunsView } from "./runs.jsx";
import { Shell } from "./shell.jsx";
import { createRoot } from "react-dom/client";
import { Theme } from "@astryxdesign/core/theme";
import { Heading } from "@astryxdesign/core/Heading";
import { Badge } from "@astryxdesign/core/Badge";
import { Button } from "@astryxdesign/core/Button";
import { Link } from "@astryxdesign/core/Link";
import { Table } from "@astryxdesign/core/Table";
import { Banner } from "@astryxdesign/core/Banner";
import { HStack } from "@astryxdesign/core/HStack";
import { VStack } from "@astryxdesign/core/VStack";
import { neutralTheme } from "@astryxdesign/theme-neutral/built";
import "./main.css";

// A link that stays in the SPA unless the browser wants it elsewhere (new tab, etc.).
function Nav({ to, children }) {
  return <Link href={to} onClick={click(to)}>{children}</Link>;
}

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
          {r.view === "chats" ? <ChatsView search={at.split("?")[1] ?? ""} /> : r.view === "agent" ? <AgentNote key={r.id} name={r.id} focus={new URLSearchParams(at.split("?")[1]).has("memory")} /> : r.view === "agents" ? <AgentList /> : <RunsView search={at.split("?")[1] ?? ""} />}
        </>
      )}
    </Theme>
  );
}

createRoot(document.getElementById("root")).render(<Shell>{(at) => <OldViews at={at} />}</Shell>);
