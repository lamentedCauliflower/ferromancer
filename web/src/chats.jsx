// The Conversation list (`chats`): the most recently used first, which is the API's order, each with its Agent and its title (the first message, or "nothing yet"),
// each a link. `?agent=` narrows it, as `chats --agent` does. It looks like the Task Run list, so it takes its row styles.
import { click, loading, useJSON } from "./data.js";

export function ChatsView({ search }) {
  const agent = new URLSearchParams(search).get("agent");
  const [all, error] = useJSON("/api/conversations");
  const chats = all?.filter((c) => !agent || c.agent === agent);
  return (
    <section className="runs chats">
      <h1>{agent ? `Conversations with ${agent}` : "Conversations"}</h1>
      {!chats ? <p>{loading("Conversations", error)}</p> : !chats.length ? <p>No Conversations.</p> : chats.map((c) => (
        <a key={c.id} href={`/chat/${c.id}`} onClick={click(`/chat/${c.id}`)} className="run">
          <span className="id">#{c.id}</span>
          <span className="agent">{c.agent}</span>
          <span className="item">{c.title ?? "nothing yet"}</span>
        </a>
      ))}
    </section>
  );
}
