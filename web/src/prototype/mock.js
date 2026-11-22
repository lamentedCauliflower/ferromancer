// PROTOTYPE, throw away: an in-memory stand-in for the backend. Agents carry a human name and a `title` here, which the real API does not have; so `npm run prototype` shows every variant with Ferro-shaped
// data and no VM. A Chat Run carries its `conversation` here; the real /api/runs leaves it out (the runs table has the column).
// data and no VM. It patches fetch and EventSource for /api and /auth only. Nothing persists; a reload starts over.

const NOW = Date.now();
const MIN = 60e3, HOUR = 60 * MIN, DAY = 24 * HOUR;
const iso = (ms) => new Date(ms).toISOString().replace(/\.\d+Z$/, "Z");
const nextMidnight = () => { const d = new Date(NOW); d.setUTCHours(24, 0, 0, 0); return d.getTime(); };
let seed = 7;
const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
const pick = (xs) => xs[Math.floor(rnd() * xs.length)];

const agents = [
  { name: "maren", title: "Head of Product", role: "owner", description: "Turns discussed ideas into PRDs and creates repositories.", reports_to: null, model: "anthropic/claude-opus-5-5", chatable: true, cap: 5, timeout: 3600, max: null },
  { name: "ingrid", title: "Data Architect", role: "planner", description: "Breaks a PRD into blocked tickets and assigns them.", reports_to: "maren", model: "deepseek/deepseek-flash", chatable: false, cap: 2, timeout: 1800, max: null },
  { name: "tomas", title: "Engineer", role: "implementer", description: "Implements tickets on DeepSeek.", reports_to: "ingrid", model: "deepseek/deepseek-flash", chatable: false, cap: 1, timeout: 2400, max: 2 },
  { name: "amara", title: "Frontend Engineer", role: "implementer", description: "May have one Run at a time.", reports_to: "ingrid", model: "anthropic/claude-sonnet-5-5", chatable: true, cap: 3, timeout: 2400, max: 1 },
  { name: "wei", title: "Staff Engineer", role: "reviewer", description: "Reviews and merges pull requests.", reports_to: "maren", model: "anthropic/claude-sonnet-5-5", chatable: false, cap: 2, timeout: 1200, max: null },
  { name: "jonas", title: "Technical Writer", role: "reviewer", description: "Second reviewer, for docs changes.", reports_to: "maren", model: "deepseek/deepseek-flash", chatable: false, cap: null, timeout: 1200, max: null },
].map((a) => ({ ...a, healthy: true, reason: null, paused: false, paused_until: null, last_unpause: null }));
const agent = (n) => agents.find((a) => a.name === n);
Object.assign(agent("jonas"), { healthy: false, reason: "Gitea refused the Agent's token (401)" });
Object.assign(agent("tomas"), { paused: true, paused_until: iso(nextMidnight()) });
agent("amara").last_unpause = { by: "op", at: iso(NOW - 26 * HOUR) };

const RETENTION_DAYS = 1;
const REPOS = ["op/hyttebok", "op/vaktliste"];

// Each step: [command, result, is_error]. The last message is the Agent's own account of the Run.
const SCRIPTS = {
  owner: (r) => [["gt repo view " + r.repo, `name: ${r.repo.split("/")[1]}\nopen issues: 6`], ["gt issue view " + r.issue + " --comments", "PRD discussion, 4 comments"], ["gt issue edit " + r.issue + " --body-file prd.md", ""], `Wrote the PRD into #${r.issue} and assigned it to ingrid.`],
  planner: (r) => [["gt issue view " + r.issue + " --repo " + r.repo, "PRD: guestbook entries with photos"], ["gt issue create --title \"Entries table\" --assignee tomas", `created #${r.issue + 1}`], ["gt issue create --title \"Entry form\" --assignee amara --blocked-by " + (r.issue + 1), `created #${r.issue + 2}`], `Filed #${r.issue + 1} and #${r.issue + 2}; #${r.issue + 2} is blocked by #${r.issue + 1}.`],
  implementer: (r) => [["gt issue view " + r.issue + " --repo " + r.repo + " --comments", "Entries table: id, cabin, author, text, created_at"], ["git switch -c ticket-" + r.issue, "Switched to a new branch 'ticket-" + r.issue + "'"], ["rg -n \"struct Entry\" src", "src/entry.rs:4:pub struct Entry {"], ["cargo test", "test result: ok. 23 passed; 0 failed"], ["git push -u origin ticket-" + r.issue, "branch 'ticket-" + r.issue + "' set up to track 'origin/ticket-" + r.issue + "'"], ["gt pr create --title \"Entries table (#" + r.issue + ")\" --reviewer wei --no-input", `created pull request #${r.issue + 1}`], `Opened #${r.issue + 1} for #${r.issue}; wei is asked to review.`],
  reviewer: (r) => [["gt pr view " + r.issue + " --repo " + r.repo + " --comments", "Entries table (#" + (r.issue - 1) + "), +142 -3"], ["gt pr diff " + r.issue, "diff --git a/src/entry.rs b/src/entry.rs\n+pub struct Entry {"], ["cargo test", "test result: ok. 23 passed; 0 failed"], ["gt pr review " + r.issue + " --request-changes --body \"created_at must be UTC\"", "review submitted"], `Requested changes on #${r.issue}: created_at is stored in local time.`],
};
const FAILS = { failed: ["cargo test", "error[E0308]: mismatched types\n --> src/entry.rs:31:18\nerror: could not compile `hyttebok` due to 1 previous error", true], timed_out: ["nix build .#default", "building '/nix/store/…-hyttebok-0.1.0.drv'…", false] };

function transcriptOf(r) {
  const role = agent(r.agent).role;
  const steps = SCRIPTS[role](r);
  const end = typeof steps.at(-1) === "string" ? steps.pop() : null;
  const items = [{ type: "message", role: "user", text: `You are ${r.agent}, this Ferro's ${agent(r.agent).title} (${role}). Work on ${r.repo}#${r.issue} (${r.trigger}).` }];
  const take = r.state === "succeeded" ? steps.length : Math.max(1, steps.length - 2);
  steps.slice(0, take).forEach(([cmd, result, err], i) => items.push({ type: "tool_call", id: `c${i}`, name: "bash", args: { command: cmd }, result, is_error: !!err }));
  if (FAILS[r.state]) { const [cmd, result, err] = FAILS[r.state]; items.push({ type: "tool_call", id: "cx", name: "bash", args: { command: cmd }, result, is_error: err }); }
  if (r.state === "succeeded" && end) items.push({ type: "message", role: "assistant", text: end });
  return items;
}

// History: about 34 hours of Task Runs, so the list crosses at least one UTC midnight.
const runs = [];
let id = 371, t = NOW - 34 * HOUR, issue = 3;
const order = [["ingrid", "issue"], ["tomas", "issue"], ["wei", "review"], ["tomas", "rework"], ["wei", "review"], ["amara", "issue"], ["wei", "review"], ["maren", "issue"]];
for (let k = 0; t < NOW - 25 * MIN; k++) {
  const [a, trigger] = order[k % order.length];
  if (k % order.length === 0) issue += 3;
  const ag = agent(a);
  const long = rnd() < 0.06;
  const dur = long ? ag.timeout * 1000 : (40 + rnd() * 900) * 1000;
  const state = long ? "timed_out" : pick(["succeeded", "succeeded", "succeeded", "succeeded", "succeeded", "succeeded", "failed", "succeeded", "cancelled"]);
  const cheap = ag.model.startsWith("deepseek");
  const r = { id: id++, agent: a, state, trigger, repo: REPOS[(k >> 3) % 2], issue: trigger === "issue" ? issue : issue + 1, started_at: iso(t), ended_at: iso(t + dur), exit_reason: null };
  r.exit_reason = { succeeded: "pi exited with exit status: 0", failed: "pi exited with exit status: 1", timed_out: `timed out after ${ag.timeout} s`, cancelled: "cancelled by op" }[state];
  r.cost = +((cheap ? 0.004 : 0.03) + rnd() * (cheap ? 0.09 : 0.4)).toFixed(4);
  r.tokens = Math.round(r.cost * (cheap ? 900000 : 60000));
  runs.push(r);
  t += dur + (2 + rnd() * 50) * MIN;
}
const midnight = nextMidnight() - DAY;
// tomas's spend today went over its cap of $1, which is why it is paused now.
const tomasToday = runs.filter((r) => r.agent === "tomas" && Date.parse(r.started_at) >= midnight).reduce((s, r) => s + r.cost, 0);
if (tomasToday < 1.02) {
  const last = runs.findLast((r) => r.agent === "tomas" && Date.parse(r.started_at) >= midnight) ?? runs.at(-1);
  if (last.agent === "tomas") last.cost = +(last.cost + 1.02 - tomasToday).toFixed(4);
}
runs.push({ id: id++, agent: "maren", state: "running", trigger: null, repo: null, issue: null, conversation: 11, started_at: iso(NOW - 9 * MIN), ended_at: null, exit_reason: null, cost: 0.21, tokens: 14200 });
const chatRun = runs.at(-1);
runs.push({ id: id++, agent: "amara", state: "running", trigger: "issue", repo: "op/hyttebok", issue: 14, started_at: iso(NOW - 6 * MIN), ended_at: null, exit_reason: null, cost: 0.08, tokens: 5100 });
runs.push({ id: id++, agent: "wei", state: "starting", trigger: "review", repo: "op/vaktliste", issue: 22, started_at: iso(NOW - 40e3), ended_at: null, exit_reason: null, cost: null, tokens: null });
const transcripts = new Map();
const transcript = (r) => {
  if (!transcripts.has(r.id)) transcripts.set(r.id, r.trigger ? (r.state === "running" || r.state === "starting" ? transcriptOf({ ...r, state: "succeeded" }).slice(0, r.state === "starting" ? 1 : 3) : transcriptOf(r)) : []);
  return transcripts.get(r.id);
};

const conversations = [
  { id: 7, agent: "maren", title: "Should vaktliste keep shifts in Postgres or a flat file?", created_at: iso(NOW - 30 * HOUR), updated_at: iso(NOW - 29 * HOUR), run: null, history: [
    { type: "message", role: "user", text: "Should vaktliste keep shifts in Postgres or a flat file?" },
    { type: "tool_call", id: "h1", name: "bash", args: { command: "gt repo view op/vaktliste" }, result: "open issues: 4", is_error: false },
    { type: "message", role: "assistant", text: "Postgres. Two people edit the roster at once on Sunday nights, and a flat file would need its own locking.\n\n- one table `shifts`\n- a unique index on `(person, day)`" },
  ] },
  { id: 9, agent: "amara", title: "Why did #14 fail its first review?", created_at: iso(NOW - 3 * HOUR), updated_at: iso(NOW - 3 * HOUR), run: null, history: [
    { type: "message", role: "user", text: "Why did #14 fail its first review?" },
    { type: "message", role: "assistant", text: "wei asked for `created_at` in UTC. I stored local time from the cabin's clock. The Rework is pushed." },
  ] },
  { id: 11, agent: "maren", title: "Draft a PRD for hyttebok photo uploads", created_at: iso(NOW - 10 * MIN), updated_at: iso(NOW - 9 * MIN), run: chatRun.id, history: [] },
];
transcripts.set(chatRun.id, [
  { type: "message", role: "user", text: "Draft a PRD for hyttebok photo uploads" },
  { type: "tool_call", id: "q0", name: "bash", args: { command: "gt issue list --repo op/hyttebok --label prd" }, result: "#2 Guestbook entries (closed)", is_error: false },
  { type: "tool_call", id: "q1", name: "memory", args: { action: "append" }, result: "Noted: hyttebok guests are mostly offline at the cabin; uploads must queue.", is_error: false },
  { type: "message", role: "assistant", text: "Before I write it, one choice is yours." },
  { type: "question", id: "where", kind: "choice", title: "Where should uploaded photos live?", options: ["Gitea LFS", "A volume on the Ferro", "Leave photos out of v1"], answer: null },
]);

const memory = {
  maren: { content: "# Notes\n\n- The Operator prefers Postgres over files.\n- hyttebok guests are mostly offline at the cabin; uploads must queue.\n", last_change: { at: Math.floor((NOW - 8 * MIN) / 1000), conversation: 11, actor: null } },
  amara: { content: "", last_change: null },
};

// Live streams: subscribers per Run, so a sent message or an answer reaches an open page.
const subs = new Map();
const emit = (runId, index) => subs.get(runId)?.forEach((es) => es._send("item", { index, item: transcripts.get(runId)[index] }));
const push = (runId, item) => { const xs = transcript(runs.find((r) => r.id === runId)); xs.push(item); emit(runId, xs.length - 1); return xs.length - 1; };
const fill = (runId, index, patch) => { Object.assign(transcripts.get(runId)[index], patch); emit(runId, index); };

// The live Task Runs keep working: a tool call appears running, then gets its result.
const MORE = [["cargo clippy -- -D warnings", "Finished `dev` profile in 4.12s"], ["sed -n 1,40p src/entry.rs", "pub struct Entry {\n    pub id: i64,"], ["cargo test entry", "test result: ok. 6 passed; 0 failed"], ["git commit -am \"Store created_at in UTC\"", "[ticket-14 3f9a2c1] Store created_at in UTC"], ["rg -n created_at src", "src/entry.rs:12:    pub created_at: OffsetDateTime,"]];
let tick = 0;
setInterval(() => {
  for (const r of runs.filter((r) => r.trigger && (r.state === "running" || r.state === "starting"))) {
    if (r.state === "starting" && tick % 3 === 2) r.state = "running";
    const [cmd, result] = MORE[(tick + r.id) % MORE.length];
    const i = push(r.id, { type: "tool_call", id: `m${tick}`, name: "bash", args: { command: cmd }, result: null, is_error: false });
    setTimeout(() => fill(r.id, i, { result }), 1600);
    r.cost = +((r.cost ?? 0) + 0.003).toFixed(4);
  }
  tick++;
}, 4200);

const json = (body, status = 200) => new Response(body == null ? null : JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
const summary = ({ cap, timeout, max, last_unpause, ...a }) => a;
const spent = (n, since = midnight) => +runs.filter((r) => r.agent === n && Date.parse(r.started_at) >= since).reduce((s, r) => s + (r.cost ?? 0), 0).toFixed(4);
const runOut = ({ cost, tokens, ...r }) => r;

function api(method, url, body) {
  const u = new URL(url, location.origin), p = u.pathname, q = u.searchParams;
  let m;
  if (p === "/api/me") return json({ login: "op" });
  if (p === "/api/escalations") return json({ issues: 2, pulls: 1 });
  if (p === "/auth/logout") return json(null, 204);
  if (p === "/api/agents") return json(agents.map(summary));
  if ((m = p.match(/^\/api\/agents\/([^/]+)$/))) {
    const a = agent(decodeURIComponent(m[1]));
    if (!a) return json(null, 404);
    const last = a.last_unpause && Date.parse(a.last_unpause.at) > midnight ? Date.parse(a.last_unpause.at) : midnight;
    return json({ ...summary(a), limits: { daily_cost_cap: a.cap, run_timeout: a.timeout, max_concurrent_runs: a.max }, spent_today: spent(a.name), cap_spent: spent(a.name, last), last_unpause: a.last_unpause, runs: runs.filter((r) => r.agent === a.name).slice(-10).reverse().map(runOut) });
  }
  if ((m = p.match(/^\/api\/agents\/([^/]+)\/unpause$/))) {
    const a = agent(m[1]);
    if (!a.paused) return json(null, 409);
    Object.assign(a, { paused: false, last_unpause: { by: "op", at: iso(Date.now()) } });
    return json(null, 204);
  }
  if ((m = p.match(/^\/api\/agents\/([^/]+)\/memory$/))) {
    const mem = (memory[m[1]] ??= { content: "", last_change: null });
    if (method === "PUT") Object.assign(mem, { content: body.content, last_change: { at: Math.floor(Date.now() / 1000), conversation: null, actor: "op" } });
    return json({ ...mem, max_bytes: 16 * 1024 });
  }
  if (p === "/api/runs") {
    let xs = runs.slice().reverse();
    for (const k of ["agent", "state", "repo", "trigger"]) if (q.get(k)) xs = xs.filter((r) => r[k] === q.get(k));
    if (q.get("before")) xs = xs.filter((r) => r.id < +q.get("before"));
    const limit = +(q.get("limit") ?? 25);
    // Not in the real API: cost and tokens per Run in the list, which variant C's receipts need.
    return json({ runs: xs.slice(0, limit), next: xs.length > limit ? xs[limit - 1].id : null });
  }
  if ((m = p.match(/^\/api\/runs\/(\d+)$/))) {
    const r = runs.find((r) => r.id === +m[1]);
    if (!r) return json(null, 404);
    const expired = r.ended_at && Date.parse(r.ended_at) < NOW - RETENTION_DAYS * DAY;
    return json({ ...runOut(r), item_url: r.repo ? `/gitea/${r.repo}/issues/${r.issue}` : null, tokens: r.tokens, cost: r.cost, transcript: expired ? null : transcript(r), transcript_expired: !!expired, retention_days: RETENTION_DAYS });
  }
  if ((m = p.match(/^\/api\/runs\/(\d+)\/cancel$/))) {
    const r = runs.find((r) => r.id === +m[1]);
    if (r.ended_at) return json({ state: r.state }, 409);
    Object.assign(r, { state: "cancelled", ended_at: iso(Date.now()), exit_reason: "cancelled by op" });
    subs.get(r.id)?.forEach((es) => es._send("end", {}));
    return json({ state: "cancelled" });
  }
  if (p === "/api/conversations" && method === "POST") {
    const c = { id: Math.max(...conversations.map((c) => c.id)) + 1, agent: body.agent, title: null, created_at: iso(Date.now()), updated_at: iso(Date.now()), run: null, history: [] };
    conversations.push(c);
    return json({ id: c.id, agent: c.agent }, 201);
  }
  if (p === "/api/conversations") return json(conversations.slice().sort((a, b) => b.updated_at.localeCompare(a.updated_at)).map(({ run, history, ...c }) => c));
  if ((m = p.match(/^\/api\/conversations\/(\d+)$/))) {
    const c = conversations.find((c) => c.id === +m[1]);
    return c ? json(c) : json(null, 404);
  }
  if ((m = p.match(/^\/api\/conversations\/(\d+)\/questions$/))) {
    const c = conversations.find((c) => c.id === +m[1]);
    return json(c?.run ? transcript(runs.find((r) => r.id === c.run)).filter((x) => x.type === "question" && !x.answer).map((x) => ({ run: c.run, ...x })) : []);
  }
  if ((m = p.match(/^\/api\/conversations\/(\d+)\/messages$/))) {
    const c = conversations.find((c) => c.id === +m[1]);
    if (!c.run) {
      const r = { id: id++, agent: c.agent, state: "running", trigger: null, repo: null, issue: null, conversation: c.id, started_at: iso(Date.now()), ended_at: null, exit_reason: null, cost: 0, tokens: 0 };
      runs.push(r);
      transcripts.set(r.id, []);
      c.run = r.id;
    }
    Object.assign(c, { title: c.title ?? body.text.slice(0, 80), updated_at: iso(Date.now()) });
    const run = c.run;
    setTimeout(() => push(run, { type: "message", role: "user", text: body.text }), 50);
    setTimeout(() => { const i = push(run, { type: "tool_call", id: `t${Date.now()}`, name: "bash", args: { command: "gt issue list --repo op/hyttebok" }, result: null, is_error: false }); setTimeout(() => fill(run, i, { result: "#14 Entries table\n#15 Entry form" }), 900); }, 700);
    setTimeout(() => push(run, { type: "message", role: "assistant", text: `(prototype reply) Read: _${body.text.slice(0, 60)}_. hyttebok has two open tickets; nothing here blocks that.` }), 2200);
    return json({ run }, 202);
  }
  if ((m = p.match(/^\/api\/conversations\/(\d+)\/questions\/([^/]+)\/answer$/))) {
    const c = conversations.find((c) => c.id === +m[1]);
    const xs = transcripts.get(c.run) ?? [];
    const i = xs.findIndex((x) => x.type === "question" && x.id === decodeURIComponent(m[2]));
    if (i < 0 || xs[i].answer) return json(null, 409);
    fill(c.run, i, { answer: body });
    setTimeout(() => push(c.run, { type: "message", role: "assistant", text: "Understood. Writing the PRD into op/hyttebok#18 now." }), 1200);
    return json(null, 204);
  }
  return json({ error: "not in the prototype mock" }, 404);
}

const realFetch = window.fetch.bind(window);
window.fetch = async (input, init = {}) => {
  const url = typeof input === "string" ? input : input.url;
  if (!/^\/(api|auth)\//.test(url)) return realFetch(input, init);
  await new Promise((r) => setTimeout(r, 120));
  return api(init.method ?? "GET", url, init.body ? JSON.parse(init.body) : null);
};

window.EventSource = class {
  constructor(url) {
    this.ls = {};
    const runId = +url.match(/\/api\/runs\/(\d+)\/events/)[1];
    const r = runs.find((r) => r.id === runId);
    (subs.get(runId) ?? subs.set(runId, new Set()).get(runId)).add(this);
    this.close = () => subs.get(runId).delete(this);
    setTimeout(() => {
      transcript(r).forEach((item, index) => this._send("item", { index, item }));
      if (r.ended_at) this._send("end", {});
    }, 80);
  }
  addEventListener(type, fn) { (this.ls[type] ??= []).push(fn); }
  _send(type, data) { (this.ls[type] ?? []).forEach((fn) => fn({ data: JSON.stringify(data) })); }
};
