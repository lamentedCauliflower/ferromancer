# Ferromancer

A focused code factory: Agents defined in Nix run the Pi harness inside a microVM and coordinate solely through a private Gitea instance.

## Language

### Installation

**Ferro**:
One running instance of Ferromancer: a single microVM containing everything (Gitea, backend, UI, Runs).
_Avoid_: instance, deployment, node

**Operator**:
The human who owns a Ferro: Gitea admin, chats with Agents, and receives escalated issues.
_Avoid_: user, admin, human

**Config Mirror**:
A read-only Gitea repository, regenerated from Nix on every pass of the main loop, through which Agents read the Ferro's Agent configuration and its environment (limits, addresses) and file change requests to the Operator.
_Avoid_: config repo, settings repo

### Agents

**Agent**:
A named, Nix-declared configuration (Pi settings, system prompt, tools, skills, Role, Gitea account) from which Runs are started. An Agent is never itself running.
_Avoid_: bot, worker, employee

**Role**:
One of exactly four permission levels an Agent holds (owner, planner, implementer, reviewer), enforced by Gitea itself rather than by prompts.
_Avoid_: permission, rank, title (a Title is something else)

**Title**:
An Agent's optional, display-only job name (for example "Lead planner"); it grants nothing and is never a Role.
_Avoid_: job, position

**Owner**:
The Role that creates repositories and turns discussed ideas into PRDs; typically one per Ferro.

**Planner**:
The Role that breaks a PRD into a plan and blocked tickets and assigns them; cannot open pull requests.

**Implementer**:
The Role that writes code and opens pull requests; cannot merge.

**Reviewer**:
The Role that reviews pull requests. Never pushes and never merges: its approval puts the pull request in the Merge Queue, and a fix, however small, is a requested change, which the author's Rework makes.

### Runs

**Run**:
One execution of an Agent in its own Workspace.
_Avoid_: session, job, heartbeat

**Task Run**:
A Run started automatically because an open, unblocked issue is assigned to the Agent, a pull request requests the Agent's review, or the pull request at the front of a Merge Queue conflicts with its base and the Agent is the Merger.

**Chat Run**:
A Run serving one Conversation while the Operator is actively chatting; ends when idle. Only Agents marked chatable in config have Chat Runs.

**Conversation**:
The persistent chat thread between a human and one Agent; outlives any single Chat Run and is resumed by the next one.
_Avoid_: chat, thread, session

**Workspace**:
The temporary Linux user and home directory belonging to exactly one Run, destroyed when the Run ends, by garbage collection, or on VM reset.
_Avoid_: sandbox, container, home

**Claim**:
Ferromancer's exclusive mark that a Run is currently handling a given issue or pull request, preventing duplicate Task Runs.
_Avoid_: lock, checkout

**Runnable**:
The state of an open issue or pull request that may start a Task Run now. It needs a single Agent assignee or a pending review request that has stood quiet for a few seconds (Gitea adds the requests of one call one at a time), no open blockers, no open pull request that closes it (a merged one counts until Gitea has closed the issue), no Claim, and a change by someone other than that Agent since the Agent's last Run on it.
_Avoid_: ready, eligible, unblocked (unblocked is only one condition)

**Rework**:
A Task Run of the Agent that opened a pull request, of any Role (an Implementer's ticket, an Owner's docs change), on that pull request after a Reviewer requested changes or the Merger handed it back. It is capped per pull request before Escalation.

**Hand-back**:
The Merger returning the pull request at the front of a Merge Queue to its author because the conflict cannot be resolved without changing what either side does, or without editing files that merged cleanly. The pull request loses its approvals and leaves the queue, and the author's Rework goes through review again.
_Avoid_: rejection, bounce

**Merge Queue**:
A repository's line of pull requests approved at their current head, with no review request open and none asking for changes, and approved by every reviewer the ticket names (when it has a `## Reviewers` section), merged by Ferromancer one at a time in the order they joined it. While the pull request at its front is being merged, Ferromancer merges nothing else in that repository.
_Avoid_: merge train, queue (unqualified)

**Merger**:
The one Agent a Ferro names to resolve conflicts at the front of its Merge Queues, required once the Ferro has a Reviewer. It holds a Role that pushes (owner or implementer), and being the Merger is not a Role.
_Avoid_: merge unit, merge agent

**Resolution**:
A Task Run of the Merger that merges the base into the pull request at the front of a Merge Queue and resolves the conflicts. Its commit merges without review, so Ferromancer accepts only a single merge commit that changes nothing beyond the conflicted files.
_Avoid_: conflict fix, rebase

**Escalation**:
Handing an item to the Operator by assigning it to them, because the Agents cannot or must not proceed.
_Avoid_: handoff, alert

**Chat Memory**:
Persistent, editable notes belonging to one Agent, visible to that Agent's Chat Runs only.
_Avoid_: memory (unqualified), knowledge base
