import { AgentNote } from "./agent.jsx";
import { ChatsView } from "./chats.jsx";
import { route } from "./data.js";
import { AgentsView, Home } from "./home.jsx";
import { Conversation, TaskRun } from "./pane.jsx";
import { RunsView } from "./runs.jsx";
import { Shell } from "./shell.jsx";
import { createRoot } from "react-dom/client";
import "./main.css";

// The view a URL names, drawn in the shell's answer area. `ferro` is what the shell polls.
function View({ at, ferro }) {
  const r = route(at.split("?")[0]), search = at.split("?")[1] ?? "";
  return r.view === "run" ? <TaskRun key={r.id} id={r.id} />
    : r.view === "chat" ? <Conversation key={r.id} id={r.id} />
    : r.view === "chats" ? <ChatsView search={search} />
    : r.view === "agent" ? <AgentNote key={r.id} name={r.id} focus={new URLSearchParams(search).has("memory")} />
    : r.view === "agents" ? <AgentsView ferro={ferro} />
    : r.view === "runs" ? <RunsView search={search} />
    : <Home ferro={ferro} />;
}

createRoot(document.getElementById("root")).render(<Shell>{(at, ferro) => <View at={at} ferro={ferro} />}</Shell>);
