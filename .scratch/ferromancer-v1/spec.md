# Spec: Ferromancer v1

Status: ready-for-agent

## Problem Statement

The Operator wants an autonomous code factory: one where Agents plan, implement, review and merge software with little human involvement, coordinating through issues and pull requests. The obvious existing option, Paperclip, tries to support every agent runtime and deployment style. The result is bloated, slow and unreliable. Its open issues show memory growth, orphaned processes, unenforced run timeouts, retry storms, duplicate parallel runs and a UI that freezes on unpaginated run lists.

The Operator wants a focused alternative with these properties:
- **One harness:** Pi.
- **One environment:** a NixOS microVM.
- **One place for persistent work:** a private Gitea.
- **Declarative:** every Agent is defined in the Operator's own Nix config.
- **Hard to break:** no Agent can permanently change its environment, no Agent can exceed the permissions of its Role, and no valid configuration can stop the Ferro from booting with Gitea available.

## Solution

Ferromancer is a NixOS module. Enabling `services.ferromancer` on a NixOS host starts one Ferro: a single qemu microVM.

**What runs inside the VM:**
- Gitea, reachable at `http://{FerroIP}/gitea/`.
- Postgres.
- The Ferromancer backend, a single Rust binary that also serves the web UI at `http://{FerroIP}/`.
- A fixed pool of Workspace users in which Runs execute.

**Agents, Roles and accounts:**
- Each Agent is declared in Nix with a Role (owner, planner, implementer or reviewer), a model, prompts, skills and extensions.
- Every Agent gets its own Gitea Bot account.
- Gitea teams and branch protection enforce what each Role may do.

**Task Runs:**
- The scheduler sweeps Gitea for Runnable items, meaning an open, unblocked issue or a pull request awaiting review or Rework.
- For each one it takes a Claim and starts a Task Run.
- A Task Run is a Pi process in a fresh Workspace, pre-seeded with a clone of the repo.

**Chat:**
- The Operator can chat with Agents that are marked chatable.
- Conversations persist and are resumable.
- Each chatable Agent has a persistent, editable Chat Memory.
- Agents can ask the Operator structured questions, which the UI shows as interactive cards.

**Web UI:**
- It shows current and historic Runs with live transcripts, cost, health and limits, and lets the Operator cancel a Run.
- It does not duplicate what Gitea already shows.

**Working flow (adapted from Matt Pocock's skills):**
1. The Operator grills an owner Agent in chat.
2. The owner writes a PRD issue.
3. A planner breaks the PRD into small blocked tickets.
4. Implementers turn tickets into pull requests.
5. Reviewers approve and merge, in series.
6. Merges close tickets, which unblocks the next ones.

The vocabulary used here is defined in GLOSSARY.md. The architectural decisions are recorded in docs/adr/0001–0004.

## User Stories

### Installing and configuring a Ferro

1. As an Operator, I want to enable a single `services.ferromancer` NixOS module, so that one rebuild gives me a complete Ferro without hand-wiring Gitea, Postgres, a proxy or a VM.
2. As an Operator, I want the Ferro to run in a microVM, so that Agents running with full shell access cannot touch my host.
3. As an Operator, I want the Ferro reachable on my LAN without changing my host's network config, so that installation is low-risk.
4. As an Operator, I want to set the VM's vCPU, memory and global concurrent-run cap, so that I can size the Ferro to my hardware.
5. As an Operator, I want to declare my own Gitea admin account (username, email, password file), so that I own the Ferro's Gitea from the first boot.
6. As an Operator, I want provider API keys referenced as file paths from sops-nix, so that secrets never enter the Nix store or my config repo.
7. As an Operator, I want to set the Gitea organisation name, with a sensible default, so that repos live under a namespace I choose.
8. As an Operator, I want structurally invalid config rejected at build time with a clear message, so that I find mistakes before deploying.
9. As an Operator, I want any configuration that passes the Nix type checks to boot a Ferro with Gitea reachable, so that a bad Agent definition can never take the factory down.
10. As an Operator, I want an Agent with a runtime problem (missing secret file, unreachable provider, unknown model) marked unhealthy and skipped rather than crashing Ferromancer, so that the other Agents keep working.
11. As an Operator, I want a Ferro with zero Agents to be valid, so that I can bring up Gitea first and add Agents later.

### Defining Agents

12. As an Operator, I want to declare an Agent with a name, Role, one-line description and model, so that hiring an Agent is a small, reviewable change to my config.
13. As an Operator, I want every other Agent setting to have a sensible default, so that a minimal Agent definition is only a few lines.
14. As an Operator, I want to choose any Pi-supported provider and model per Agent, including custom endpoints and a thinking level, so that I can match model cost to the job.
15. As an Operator, I want to give an Agent its own prompt, layered on top of a Ferro base prompt and a Role default prompt, so that I only write what is specific to that Agent.
16. As an Operator, I want to add skills per Agent from GitHub (pinned), from Ferromancer's built-in set, or written inline in my config, so that Agents have the know-how their job needs.
17. As an Operator, I want each Role to get a default skill set (owner: grill-with-docs, to-spec, domain-modeling; planner: to-tickets; implementer: implement, tdd; reviewer: code-review), so that the standard flow works out of the box.
18. As an Operator, I want to add Pi extensions per Agent as pinned packages, so that I can extend Agents without anything being installed at runtime.
19. As an Operator, I want a default extension set that brings Pi close to Claude Code (MCP, todo, web search and fetch, sub-agents), so that Agents are capable without extra setup.
20. As an Operator, I want to exclude specific tools per Agent, so that I can narrow what an Agent can do.
21. As an Operator, I want to mark an Agent as chatable, off by default, so that only Agents meant for discussion appear in the chat interface.
22. As an Operator, I want per-Agent limits (concurrent Runs, Run timeout, daily cost cap), so that a misbehaving Agent cannot burn time or money unchecked.
23. As an Operator, I want to set a display-only `reportsTo` for each Agent, so that I can express a hierarchy without it affecting permissions.

### Roles and Gitea enforcement

24. As an Operator, I want each Agent to have its own Gitea Bot account, so that every action in Gitea is attributable to a specific Agent.
25. As an Operator, I want Gitea itself to stop a planner from opening pull requests, so that Role rules hold even if a model ignores its prompt.
26. As an Operator, I want Gitea itself to stop implementers from merging and from pushing directly to `main`, so that every change goes through review.
27. As an Operator, I want only reviewers to be able to merge, with at least one approval required and no admin override, so that merging is a deliberate, gated act.
28. As an Operator, I want only owner Agents to be able to create repositories, so that repository sprawl is controlled.
29. As an Operator, I want Agents unable to create organisations or forks that sidestep repository limits, so that the Role model has no loopholes.
30. As an Operator, I want every new repository to get branch protection automatically, so that Role enforcement does not depend on an Agent remembering to set it up.
31. As an Operator, I want every new repository to be visible to all Role teams immediately, so that planners, implementers and reviewers can work on it straight away.
32. As an Agent, I want my Gitea token provided in my environment and git credentials preconfigured, so that I can use `gt` and git without handling secrets myself.

### The Config Mirror

33. As an Agent, I want to read the Ferro's Agent configuration in a Gitea repository, so that I know which Agents exist, their Roles and their domains.
34. As an owner Agent, I want each Agent's description in the Config Mirror, so that I can pick the planner whose domain best fits a PRD.
35. As an Agent, I want to request a configuration change (for example hiring a new Agent) by opening an issue assigned to the Operator, so that I can propose improvements without being able to make them.
36. As an Operator, I want the Config Mirror regenerated from Nix on every pass of the main loop, with a new commit only when content changes, so that it always reflects reality and never contains secrets.
37. As an Operator, I want Agents unable to modify the Config Mirror, so that the only source of truth for configuration remains my Nix config.

### Task Runs and scheduling

38. As an Agent, I want a Task Run started when an open issue assigned only to me has no open blockers, so that I work on tickets as soon as they become actionable.
39. As a reviewer Agent, I want a Task Run started when a pull request requests my review and it is my turn, so that reviews happen without the Operator intervening.
40. As an Agent that opened a pull request, of any Role, I want a Rework Task Run started when a reviewer requests changes on it, so that feedback is acted on promptly.
41. As an Operator, I want at most one Run working on any issue or pull request at a time, so that Agents never duplicate or collide on work.
42. As an Operator, I want a visible comment posted on an item when a Run starts, linking to that Run in the UI, so that humans and Agents can see the item is being worked on.
43. As an Operator, I want the scheduler to find Runnable items even if Gitea webhooks are lost, so that no work silently stalls.
44. As an Operator, I want Gitea events to wake the scheduler early, so that Runs start within seconds rather than waiting for the next sweep.
45. As an Operator, I want an item not re-triggered for the same Agent until someone else changes it, so that an Agent that gives up does not loop forever burning money.
46. As an Operator, I want every Task Run to leave at least one comment on its item, and a failure comment posted automatically if it does not, so that every Run leaves a trace in Gitea.
47. As an Operator, I want an item with more than one assignee treated as not Runnable, commented on once and escalated to me, so that ownership is always unambiguous.
48. As an Operator, I want an issue not Runnable while an open pull request that closes it exists, so that the work continues on the pull request rather than duplicating on the issue.
49. As an Operator, I want global and per-Agent concurrency caps respected, with the oldest Runnable item first when capacity is limited, so that work is scheduled fairly.
50. As an Operator, I want an Agent that hits its daily cost cap paused until the next day or until I unpause it, so that runaway spend is bounded.
51. As an Operator, I want a Run that exceeds its timeout killed along with every process it started, so that nothing is orphaned.
52. As an Operator, I want Runs interrupted by a VM restart marked interrupted, their Claims released, a comment posted and the items immediately Runnable again, so that upgrades and crashes don't lose work.

### Workspaces

53. As an Agent, I want a fresh Workspace with the repository already cloned at the right ref, so that I start working immediately.
54. As an Agent, I want my first prompt to name the item, the trigger kind (issue, review or Rework) and its link, so that I know exactly why I was started.
55. As an Agent, I want to use devenv, Nix and rootless Docker-compatible containers including `docker compose`, so that I can build and test any project, including containerised ones.
56. As an Agent, I want my own private network namespace with internet access, so that the ports my services and containers bind never collide with another Run's.
57. As an Agent, I want Nix builds and downloads to be cached across Runs, so that environment setup is fast after the first time.
58. As an Operator, I want each Workspace wiped when its Run ends, so that Agents cannot carry state between Runs except through Gitea.
59. As an Operator, I want Runs separated from each other by Linux user permissions, so that one Run cannot read another's files.

### Planning and delivery flow

60. As an Operator, I want to discuss an idea with a chatable owner Agent, which grills me and writes a PRD, so that work starts from a shared understanding.
61. As an owner Agent, I want to create the repository and file the PRD as an issue assigned to a planner, so that planning can begin.
62. As an owner Agent, I want to split a PRD across several planners when it spans several domains, so that each planner works within its expertise.
63. As a planner Agent, I want to turn a PRD into a plan comment and small vertical-slice tickets with blocking relationships, each assigned to a suitable implementer, so that work proceeds in dependency order.
64. As a planner Agent, I want to specify the reviewers each ticket's pull request must have, so that review requirements are set when the work is planned.
65. As a planner Agent, I want the PRD issue blocked by all of its tickets and kept assigned to me, so that I am triggered again when every ticket is done.
66. As a planner Agent, I want to verify a completed PRD and either close it or file follow-up tickets, so that nothing is left half-delivered.
67. As an implementer Agent, I want to open a pull request that closes my ticket, assign it to myself and request the planned reviewers, so that review begins automatically.
68. As a reviewer Agent, I want to approve or request changes, never push (a fix is a requested change that the author's Rework makes), and merge when my approval completes the requirement, so that good work lands quickly.
69. As an Operator, I want multiple reviewers on a pull request to run one after another, in the order they were requested, so that each review sees the previous one's outcome.
70. As an Operator, I want a pull request escalated to me after three Rework cycles, so that Agents don't argue indefinitely.
71. As an Operator, I want merging a pull request to close its ticket and so unblock dependent tickets, so that the factory keeps moving without me.
72. As an Agent, I want to escalate to the Operator by commenting and assigning the item to them, so that I have a clear path when I am stuck or need a decision.

### Chat

73. As an Operator, I want to open many Conversations with a chatable Agent and see their history, so that I can keep separate discussions separate.
74. As an Operator, I want to resume a Conversation later and have the Agent remember everything said, so that long discussions survive breaks.
75. As an Operator, I want a Chat Run ended after a period of inactivity and resumed transparently on my next message, so that idle chats don't hold resources.
76. As an Operator, I want to see the Agent's reply stream in live, including its tool calls, so that I can follow what it is doing.
77. As an Operator, I want Agents to ask me structured questions (multiple choice, free text, confirmation) shown as cards I can answer, so that grilling sessions are fast.
78. As an Operator, I want a chatting Agent to act in Gitea with its normal account and Role permissions, so that a discussion can end with a repo and a PRD issue created.
79. As a chatable Agent, I want a persistent Chat Memory shared across all my Conversations, which I can update, so that I remember the Operator's preferences and context.
80. As an Operator, I want to view and edit an Agent's Chat Memory in the UI, so that I can correct or prune what it remembers.
81. As an Operator, I want Chat Memory never shown to Task Runs, so that autonomous work depends only on what is written in Gitea.

### Observing and controlling Runs

82. As an Operator, I want to log in to the UI with my Gitea account, and nobody but Gitea admins let in, so that I don't manage a second set of credentials and strangers on my LAN can't spend my money.
83. As an Operator, I want a list of current and past Runs filterable by Agent, state and repository, so that I can find any Run quickly.
84. As an Operator, I want to watch a live Run's transcript and tool calls as they happen, so that I can understand what an Agent is doing right now.
85. As an Operator, I want each Run to show its trigger, linked Gitea item, duration, tokens, cost and exit reason, so that I can judge its outcome and price.
86. As an Operator, I want to cancel a running Run, so that I can stop an Agent heading in the wrong direction.
87. As an Operator, I want a page per Agent showing health, limits, today's spend, pause state and recent Runs, so that I can see how each Agent is doing.
88. As an Operator, I want to unpause an Agent that hit its cost cap, so that I can let important work continue.
89. As an Operator, I want to see how many items are escalated to me, with a link to them in Gitea, so that I know when the factory needs me without the UI duplicating Gitea.
90. As an Operator, I want full Run transcripts kept for a configurable period (30 days by default) and Run summaries kept forever, so that history stays useful without filling the disk.

## Implementation Decisions

### Architecture (see ADRs)

- **Hosting:** one microVM per Ferro, declared through microvm.nix on a NixOS host. It uses qemu with user-mode networking and port forwarding, so the host network is untouched. Runs are Linux users in that VM, not separate VMs (ADR 0001).
- **Roles:** enforced by Gitea teams and branch protection, never by prompts alone (ADR 0002).
- **Gitea URL:** Gitea is served under the `/gitea/` sub-path through an in-VM reverse proxy. The proxy strips the prefix and preserves escaped URIs. `ROOT_URL` is pinned and `PUBLIC_URL_DETECTION=never` (ADR 0003).
- **Scheduling:** a periodic reconcile sweep, every 60s, is the sole decider of what is Runnable. The Gitea system webhook only triggers an early sweep (ADR 0004).
- **Storage:**
  - One Postgres instance in the VM holds two databases, one for Gitea and one for Ferromancer. It listens on its Unix socket only, never TCP, so no Run can reach it.
  - One persistent state volume holds Postgres data, Gitea repositories, Conversation session files, Chat Memory, Run session files and the Nix store overlay.
  - Everything else in the guest is tmpfs and is wiped on VM restart.
- **Gitea is the only home for work.** Ferromancer's database holds only operational state: Runs, Claims, Conversations, health, pause state and the bookkeeping for the no-progress rule.

### Modules

**NixOS module (`services.ferromancer`)**
- Host side: imports microvm.nix and declares the guest. Forwards the HTTP port. Exposes the secrets directory to the guest as a read-only share.
- Guest side: Gitea with Postgres, the reverse proxy, the Workspace user pool, pasta, rootless Podman with Docker CLI and compose compatibility, a writable Nix store overlay, daemon-wide substituters including devenv's cache, and scheduled Nix GC.
- Options:
  - `org`
  - `operator` (username, email, password file)
  - `vm` (vCPU, memory, max concurrent Runs)
  - `providers.<name>` (API key file, optional base URL and API type)
  - `agents.<name>`
  - `runRetentionDays`
- `agents.<name>` options:
  - `role`, `description` and `model` are required.
  - `prompt`, `skills`, `extensions`, `tools.exclude`, `chat.enable`, `limits` and `reportsTo` have defaults.
- Assertions:
  - Agent names are unique and valid as Gitea usernames.
  - The Role is one of the four.
  - The model's provider is declared.
  - `reportsTo` refers to an existing Agent.
- Gitea and Postgres must not depend on the Ferromancer service.

**Pi bundle builder (Nix)**
- For each Agent, builds a store path holding everything Pi needs except secrets:
  - Rendered settings and models config with telemetry and update checks disabled.
  - The layered system prompt: Ferro base, then Role default, then the Agent's own.
  - The skills directory and the extensions.
- Extensions are pinned npm or git sources built at build time. `pi install` never runs in the VM. Pi itself is pinned through its flake.

**Bootstrap (provisioner)**
- Idempotent startup reconciliation of Gitea. It reads before writing, so it is safe on every boot.
- It creates or ensures:
  - The Operator admin account.
  - The org.
  - Four Role teams, each with `includes_all_repositories`.
  - The Gitea OAuth2 application for the UI.
  - The system webhook pointing at Ferromancer.
- Each Agent becomes a Bot user that is restricted, has zero repo-creation quota (except owners) and is placed in its Role team. Its token is stored in Ferromancer's database.
- Fork-without-limit and regular org creation are disabled.
- It regenerates the Config Mirror repository, committing only when content changes. Agents get read access only.
- Team unit permissions per Role:

  | Role | Issues | Pulls | Code | Can create org repos |
  |---|---|---|---|---|
  | Owner | write | write | write | yes |
  | Planner | write | none | read | no |
  | Implementer | write | write | write | no |
  | Reviewer | write | write | write | no |

**Repo protector**
- On a repository-created event, and on every sweep for any repository lacking protection, it applies the standard `main` branch protection:
  - Direct push disabled.
  - Merge whitelist set to the reviewer team.
  - Required approvals of 1.
  - Approvals whitelist set to the reviewer team.
  - Admin merge override blocked.
- It also protects every other branch, with a push whitelist of the Operator and the owner and implementer teams, so a reviewer cannot push to a pull request's branch (it needs code write to merge, so the whitelist is the only lock). No branch can then be deleted, so Gitea's package carries one patch: a merged pull request's own head branch is deleted by the merge's cleanup, which skips that check.
- AGit (`git push HEAD:refs/for/main`) is off for every Role: Gitea has no setting for it, and its push path asks only for pull request read, which a reviewer has, so the global git config hides `refs/for/` and git refuses the push. Every repo whose pull requests are on also defaults to deleting the head branch after a merge.

**Gitea client**
- A thin typed client over the Gitea REST API, covering only the endpoints used.
- Auth modes: the admin token for provisioning and sweeping, and per-Agent tokens for actions taken as that Agent.

**Runnable evaluator**
- A pure function. Inputs:
  - A snapshot of open items with assignees, requested reviewers, review states, open blockers and referencing pull requests.
  - Current Claims.
  - No-progress marks.
  - Agent health, pause and limit state.
- Output: the list of Runnable (item, Agent, trigger kind) triples in scheduling order.
- Rules:
  - **Issue trigger:** the issue is open, has exactly one assignee who is an Agent, has zero open blockers, has no open pull request that closes it, and has no Claim.
  - **Review trigger:** the pull request is open, the Agent is the first still-pending entry in `requested_reviewers`, and there is no Claim.
  - **Rework trigger:** the pull request is open, its single assignee is an Agent of any Role (its author: an Agent assigns the pull requests it opens to itself, so an owner's `docs/<slug>` pull request is reworked like an implementer's), its latest official review is "request changes" and is newer than that Agent's last Run on it, the Rework count is below the cap of 3, and there is no Claim.
  - **No progress:** an (Agent, item) pair whose last Run ended is not Runnable until the item has been updated by someone other than that Agent. Interrupted Runs are exempt.
  - **Escalation:** multiple assignees, or the Rework cap being reached, yields an Escalation action (comment once, then assign to the Operator) instead of a Run.
  - **Ordering:** oldest item first, subject to the global cap and per-Agent caps.

**Scheduler**
- Runs the sweep loop: fetches the snapshot, calls the evaluator, takes Claims atomically in Postgres, and hands Runs to the supervisor.
- Applies Escalation actions.
- Webhook deliveries are HMAC-verified and only nudge the loop.

**Run supervisor**
- Allocates a free Workspace user from the pool and wipes its home.
- Seeds the Workspace: clones the repo at the right ref and writes `gt` and git credential config.
- Starts Pi in RPC mode as a transient systemd unit under that user, inside its own user, mount and network namespaces with pasta attached, using spike 02's launch recipe. The unit carries a runtime limit equal to the timeout, a memory limit, and kill-the-whole-cgroup on stop.
- Pasta runs with no auto-forwarding (`-t none -u none -U none`) and with `--no-map-gw`. A single `-T` forward exposes Gitea on the Run's own loopback. Gitea is the only guest service a Run can reach.
- Injects provider keys, read from the secrets share, and the Agent's Gitea token as environment variables.
- Sends the first prompt, then streams events into the Run's session file and to UI subscribers.
- Ends the Run on Pi's settled event, a timeout, a cancel or a crash.
- On completion it records cost and tokens, updates no-progress marks, posts a failure comment if a Task Run left none, and releases the Claim.
- On startup it marks orphaned Runs interrupted, releases their Claims and comments on their items.

**Pi RPC client**
- Hand-written serde types for the subset of Pi's JSONL RPC protocol in use: prompt, abort, follow-up, the stats commands, message, tool and settle events, and extension UI requests and responses.
- Pinned to the Pi version in the flake.

**Limits and accounting**
- Per-Agent concurrency and daily cost come from Run rows.
- Hitting the cost cap pauses the Agent until the next UTC day or until the Operator unpauses it.
- Cumulative usage events are used to stop a Run that crosses the cap mid-flight.

**Chat**
- Manages Conversations. One Conversation maps to one persistent Pi session file plus a row.
- A Chat Run starts on the first message and ends after 15 minutes idle.
- The next message starts a new Chat Run that resumes the same session in a fresh Workspace.
- Chat Runs have the Agent's full tools and Gitea access, plus the two chat-only extensions below.

**Chat-only extensions (Pi, TypeScript, shipped with Ferromancer)**
- `ask_operator` raises an extension UI request (choices, free text or confirmation) and blocks until it is answered. The supervisor relays the request and the answer between Pi's RPC and the UI.
- `memory` reads and updates the Agent's Chat Memory file.
  - Chat Memory is copied into the Workspace at Chat Run start, appended to the system prompt, and written back on change.
  - Last write wins, with a size cap of about 16 KB.

**HTTP API**
- JSON over HTTP plus SSE, all behind the session established through Gitea OIDC, with Gitea admins only.
- Resources:
  - Runs: list with filters, detail, live event stream, cancel.
  - Agents: list, detail, unpause.
  - Conversations: list, create, history, post a message, live stream, answer a question card.
  - Chat Memory: read, replace.
  - Escalation count with a Gitea link.
- The UI uses nothing else.

**Web UI** (superseded by [the command-line UI spec](../command-line-ui/spec.md): the astryx components and pins below were removed in ticket command-line-ui/11)
- An astryx React SPA built with Vite into static assets, which the Rust binary serves.
- Uses the astryx Chat components with streaming Markdown and tool-call display.
- Question cards are composed from astryx form and selectable-card primitives.
- Run lists use Table, and transcripts use CodeBlock.
- astryx versions are pinned exactly.

**Skills (shipped with Ferromancer)**
- Ferromancer's own adaptation of grill-with-docs, to-spec, to-tickets, implement, tdd, code-review and domain-modeling.
- Rewritten for Gitea and `gt`, using native issue dependencies.
- Encode the single-assignee rule, the reviewer-request and self-assignment conventions, PRD-blocked-by-tickets, "Closes #n" in pull requests, and Escalation to the Operator.

### Schema (Ferromancer database)

- **agents_state:** health, unhealthy reason, paused-until.
- **runs:**
  - Identity and origin: Agent, kind (task or chat), trigger kind (issue, review, rework), repository, item number, item kind, Conversation.
  - Execution: Workspace user, state (starting, running, succeeded, failed, timed_out, cancelled, interrupted), start and end times, exit reason.
  - Usage: tokens, cost, session file path.
- **claims:** unique per (repository, item number), referencing a Run.
- **progress_marks:** (Agent, repository, item) to the item's update time at the end of the last Run.
- **conversations:** Agent, title, session file path, timestamps.
- **agent_tokens:** Agent to Gitea token.

## Testing Decisions

- **What a good test is:** it exercises externally observable behaviour through the highest available seam, meaning what happens in Gitea and what the API reports. It never touches internal structure. Tests should survive refactors of everything behind the seam.
- **Primary seam:** a NixOS VM test of the whole Ferro, with Pi replaced by a fake Pi. The fake Pi is a small program that speaks Pi's RPC protocol and replays a scripted sequence of actions per Agent, using the real `gt` and git against the real Gitea. Tests cover:
  - **Boot:** a zero-Agent Ferro boots, Gitea answers under `/gitea/`, and clone and push work through the sub-path.
  - **Full flow:** owner files a PRD, planner files blocked tickets, implementer opens a pull request, reviewer approves and merges, dependent tickets become Runnable, and the PRD returns to the planner.
  - **Role enforcement:** the planner cannot open a pull request, the implementer cannot merge or push to `main`, and non-owners cannot create repositories.
  - **Runnable rules:** single Claim per item, the no-progress rule, the multiple-assignee Escalation, and the Rework cap Escalation.
  - **Run lifecycle:** timeout kills the process tree, and interrupted-Run recovery works after restarting the service.
- **Secondary seam:** Rust unit tests of the Runnable evaluator, a pure function, covering the full rule table and edge cases. Inputs are snapshots and outputs are triples.
- **Spikes (done):** rootless Podman with `docker compose` works inside a pasta network namespace as a pool user in the guest. The VM tests are kept in the repo's `spikes/` directory as prior art for tickets 19, 20 and 60.
- **Manual only:** real-model smoke tests.
- **Prior art:** none in this repository yet. The nixpkgs NixOS tests for Gitea and microvm.nix's own checks are the reference for VM-test structure.

## Out of Scope

- Gitea Actions and CI runners. Merge gating comes from reviewer approval only.
- LoopForge-style script or exit-code gates.
- Steering a live Task Run from the UI. The Operator comments on the item instead.
- Agents changing configuration themselves, or a writable Config Mirror.
- One VM per Run.
- Non-NixOS hosts.
- TLS termination. The Ferro is plain HTTP on the LAN.
- Multiple Ferros coordinating.
- Forgejo or any forge other than Gitea.
- Budgets beyond the per-Agent daily cost cap.
- Plan-mode and permission-prompt Pi extensions.
- Any notification channel beyond Gitea's own notifications.
- Org-chart visualisation beyond showing `reportsTo` on an Agent's page.

## Further Notes

- **Spike 01 (pasta isolation): works.** Proven in a two-node NixOS VM test (guest with pool users `pool1`/`pool2`, plus an outside HTTP server), passt 2026_07_16.
  - Invocation, run as the pool user: `pasta --config-net -t none -u none -T none -U none -- <cmd>`.
  - Both users bound `:5432` at once in separate namespaces. Each namespace's `127.0.0.1:5432` answered with its own listener.
  - Both reached the outside HTTP server (`curl` succeeds).
  - A port bound in one namespace was unreachable from the other namespace, the guest's host namespace, and the outside node, on loopback, the gateway and every guest address.
  - **Pasta's default auto-forwards ports bound in the namespace to the host's loopback.** Without `-t none -u none`, the second user's bind collides on the host side, and the host's `127.0.0.1:5432` reaches the first user's service. The Run supervisor must always pass those flags.
  - `--config-net` copies the host's address into the namespace, so the namespace's own address equals the guest's. It is not a route to the host.
  - Target namespaces by the child pid, not the pasta pid: `pgrep -f` also matches the pasta process, which lives in the host netns.
- **Spike 02 (rootless Podman + compose in pasta): works, with a changed launch recipe and one open flake.** Proven in a two-node NixOS VM test (podman 6.1.4, passt 2026_07_16, `docker-compose`, a plain-HTTP registry on the second node).
  - **Spike 01's `pasta -- <cmd>` cannot host Podman.** Pasta's own userns maps the pool user to uid 0 with a single id, so Podman thinks it is rootful (`/var/lib/containers` denied) and containers cannot `setuid` (no postgres).
  - **Working recipe, run as the pool user:** create the userns and netns ourselves, then attach pasta with `--netns`:
    ```
    export _CONTAINERS_USERNS_CONFIGURED=done _CONTAINERS_ROOTLESS_UID=$(id -u) _CONTAINERS_ROOTLESS_GID=$(id -g)
    unshare --user --map-root-user --map-auto --mount -- sh -c '
      mount -t tmpfs none /run/systemd            # hides systemd from aardvark-dns, see below
      NS=$XDG_RUNTIME_DIR/pasta-ns; touch $NS; unshare --net=$NS true
      pasta --config-net -t none -u none -T none -U none --netns $NS
      exec nsenter --net=$NS -- <run command>'
    ```
  - Inside, uid 0 maps to the pool user and uids 1..65536 map to its subuid range, so Podman sees a normal rootless setup. The `_CONTAINERS_*` variables are what `podman unshare` sets. Pasta quits when the netns bind mount disappears with the mount namespace.
  - **NixOS settings required:** `virtualisation.podman.enable` with `dockerCompat`, `users.users.<pool>.autoSubUidGidRange = true`, `pkgs.docker-compose` and `pkgs.passt` in the system packages. The setuid `newuidmap` wrappers come from `/run/wrappers/bin`, which must be on the unit's `PATH`.
  - **Unit settings:** transient system unit with `User=<pool>`, `Delegate=yes`, `RuntimeDirectory=<pool>`, `XDG_RUNTIME_DIR=/run/<pool>` and `PATH=/run/wrappers/bin:/run/current-system/sw/bin`.
  - **Podman settings:** `containers.conf` with `cgroup_manager = "cgroupfs"` and `events_logger = "file"`, since there is no user systemd session. Storage is the default overlay under `$HOME`; native overlay works on kernel 6.18 and needs no `ignore_chown_errors`. `vfs` also works but is slow.
  - **Compose:** start `podman system service --time=0 unix://$XDG_RUNTIME_DIR/podman.sock` and set `DOCKER_HOST` to it. `docker compose` is `podman compose`, which delegates to `docker-compose`.
  - **aardvark-dns needs the `/run/systemd` mask.** Without it, bridge networks fail with "Failed to connect to user scope bus". Compose-defined networks and service-name DNS then work.
  - **Results:** a two-service project (`web` with a published port, `probe` curling `web:8080`) came up for both pool users at the same time, each on `:8080`. The published port answered from its own namespace, and service DNS worked. It was unreachable from the other namespace, via the gateway and via the guest address. Image pulls from the outside registry worked inside the namespace.
  - **The flake (ticket 60): a Podman bug, fixed by a patch.** The second container the `podman system service` starts after a bridge network's first setup failed with "crun: executable file `sh` not found in $PATH", after a ~60 s stall. Through the service and compose it failed on the first `up -d` every time (9 of 9 fresh starts, `podman --remote run` of two containers included), where plain `podman run` from the CLI never did (0 of 16). Podman's rootless network setup (`rootlessnetns.runInner`, run inside `netns.Do`) calls `unshare(CLONE_NEWNS)` on the Go thread it is locked to and never undoes it. `Do` unlocks the thread when it returns, so the Go runtime reuses it for later goroutines, and any mount they make lands in that thread's private mount namespace. The next container's overlay rootfs is then mounted where `crun` cannot see it (an empty rootfs, so `sh` is "not found", or "unknown FS magic" on its netns file). The 60 s is `netns.UnmountNS` retrying `os.Remove` of the container's netns file 6000 times at 10 ms, because the bind mount of it lives on in the stray namespace (the "still busy" lines, and the failed overlay unmounts, are this; they are consequences, not causes). Evidence: after the first container, one thread of the service had a different `/proc/<pid>/task/<tid>/ns/mnt` from the rest, and after the second the service's own leader thread did too. It does not depend on storage (overlay or `vfs`), on pasta, or on the image. Fix: `nix/podman-netns-thread.patch` (one `runtime.LockOSThread()` in the closure, so the thread stays locked and is discarded when the goroutine ends), applied by `nix/podman.nix`; ticket 20 sets `virtualisation.podman.package` to it. With it, `spikes/02-podman-compose/flake_test.nix` passes 20 consecutive `up -d`, `down` cycles with no retry on the production launch recipe (`--arg patched false` reproduces the failure on the first `up -d`). Drop the patch when the pinned Podman has the upstream fix.
  - **Launch recipe pitfall (found by that test):** the netns bind-mount file must not be `$XDG_RUNTIME_DIR/netns`. Rootless Podman keeps its containers' network namespaces in a directory of that name, and fails the first container with "mkdir /run/<pool>/netns: not a directory". `nix/guest.nix` used that name; it is now `pasta-ns`, as in the spike.
  - **Pasta's gateway is a route to the guest's loopback.** By default `10.0.2.2` inside the namespace reaches services bound to the guest's `127.0.0.1` (Gitea, Postgres). Agents need that for Gitea. If it is not wanted, pasta's `--no-map-gw` closes it.
  - The test image must set `PATH` and have `/tmp`. The first test image lacked both and failed in confusing ways.
- **Risks to retire early:**
  - ~~The intermittent container start failure under pasta (ticket 60)~~: found, a Podman bug, patched (see spike 02).
  - Guest-loopback exposure through pasta's gateway (closed by socket-only Postgres, `--no-map-gw` and a single Gitea forward, tickets 03 and 19).
  - Pi's RPC protocol has no stability guarantee. Pin Pi and keep the serde types narrow.
  - astryx is in beta with frequent releases. Pin exactly.
  - Gitea sub-path quirks.
  - Webhooks to the in-VM backend require Gitea's allowed-host list to permit loopback.
- **Gitea quirks:**
  - Bot users receive no Gitea notifications, so the scheduler must not rely on the notifications API.
  - The dependency list includes closed blockers, so the evaluator must filter by state.
  - Use the `gt` CLI, not `tea`, which is being archived. `gt` needs Gitea 28 or newer.
- **microvm.nix:** avoid memory hotplug with virtiofs, which has a known guest-crash bug.
- **Skills:** Matt Pocock's upstream skills were renamed recently: to-prd became to-spec, and to-issues and to-plan merged into to-tickets. Ferromancer's adapted copies are vendored and pinned, not tracked live.
