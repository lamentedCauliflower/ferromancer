# Ticket dependency graph

Generated from each ticket's `Blocked by` and `Status` lines. Arrows point from blocker to blocked ticket. Green is done, blue is ready to start, red edges are the critical path.

- **Done (21/72):** 01 Spike: isolate a pool user's network with pasta, 02 Spike: rootless Podman compose inside a pasta namespace, 03 Boot a microVM with Postgres and Gitea, 04 Serve Gitea at /gitea/ and reach it from the host, 05 Backend serves / with database migrations, 06 Create the Operator account and org at bootstrap, 07 Secrets share into the guest, 08 Declare agents and create their Bot accounts, 09 Role teams enforce permissions, 10 Protect main on new repos, 12 Fake Pi and Rust Pi RPC client, 13 Run supervisor with Workspace pool, 14 Sweep starts a Task Run from an assigned issue, 37 astryx SPA built by Nix and served by the binary, 61 Share only declared secrets into the Ferro, 63 Provisioning isolates failing Agents, 68 Agents never hold repo admin, 69 Narrow the backend's systemd rights, 70 Sweep never blocks on a full Workspace pool, 71 Converge Role teams only on drift, 72 Gitea requires sign-in, and Agents are never adopted
- **Ready now:** 11 Config Mirror, 15 Pi bundle builder, 19 Each Run gets its own pasta namespace, 21 Shared Nix store, substituters and devenv for Runs, 22 Park issues with an open closing PR, 23 Review trigger and reviewer merge (single reviewer), 27 No-progress rule, 28 Multiple-assignee Escalation, 29 Every Run leaves a comment, 31 Webhook wake-up, 32 Run timeout kills the cgroup, 33 Global and per-Agent concurrency caps, 34 Daily cost cap pauses the Agent, 35 Interrupted-Run recovery after restart, 36 Session file retention, 38 Gitea OIDC login, admins only, 60 Diagnose intermittent container start failure under pasta, 62 Agents are true Gitea Bot accounts, 64 Host-to-Ferro end-to-end test, 65 Ferromancer uses its own Gitea admin token, 66 Ferro VM options: size, run cap and address, 67 Deprovision removed Agents
- **Critical path (6 tickets left):** 38 → 39 → 40 → 41 → 52 → 54

```mermaid
flowchart LR
  subgraph Spikes["Spikes"]
    T01["01 Spike: isolate a pool user's network with pasta"]
    T02["02 Spike: rootless Podman compose inside a pasta namespace"]
    T60["60 Diagnose intermittent container start failure under pasta"]
  end
  subgraph Foundation["Foundation"]
    T03["03 Boot a microVM with Postgres and Gitea"]
    T04["04 Serve Gitea at /gitea/ and reach it from the host"]
    T05["05 Backend serves / with database migrations"]
    T06["06 Create the Operator account and org at bootstrap"]
    T07["07 Secrets share into the guest"]
  end
  subgraph AgentsRoles["Agents & Roles"]
    T08["08 Declare agents and create their Bot accounts"]
    T09["09 Role teams enforce permissions"]
    T10["10 Protect main on new repos"]
    T11["11 Config Mirror"]
  end
  subgraph TaskRuns["Task Runs"]
    T12["12 Fake Pi and Rust Pi RPC client"]
    T13["13 Run supervisor with Workspace pool"]
    T14["14 Sweep starts a Task Run from an assigned issue"]
  end
  subgraph RealPi["Real Pi"]
    T15["15 Pi bundle builder"]
    T16["16 Real Pi runs with provider keys"]
    T17["17 Package skills and extensions"]
    T18["18 Default extension set"]
  end
  subgraph Workspacetoolbox["Workspace toolbox"]
    T19["19 Each Run gets its own pasta namespace"]
    T20["20 Runs can use rootless Podman and compose"]
    T21["21 Shared Nix store, substituters and devenv for Runs"]
  end
  subgraph Deliveryflow["Delivery flow"]
    T22["22 Park issues with an open closing PR"]
    T23["23 Review trigger and reviewer merge (single reviewer)"]
    T24["24 Reviewers run in series"]
    T25["25 Rework trigger"]
    T26["26 Rework cap escalates to the Operator"]
    T27["27 No-progress rule"]
    T28["28 Multiple-assignee Escalation"]
    T29["29 Every Run leaves a comment"]
    T30["30 Full-flow end-to-end VM test"]
    T31["31 Webhook wake-up"]
  end
  subgraph Limitsrecovery["Limits & recovery"]
    T32["32 Run timeout kills the cgroup"]
    T33["33 Global and per-Agent concurrency caps"]
    T34["34 Daily cost cap pauses the Agent"]
    T35["35 Interrupted-Run recovery after restart"]
    T36["36 Session file retention"]
  end
  subgraph UI["UI"]
    T37["37 astryx SPA built by Nix and served by the binary"]
    T38["38 Gitea OIDC login, admins only"]
    T39["39 Run list with filters"]
    T40["40 Run detail for finished Runs"]
    T41["41 Live Run detail over SSE"]
    T42["42 Cancel a Run"]
    T43["43 Agent page"]
    T44["44 Unpause an Agent"]
    T45["45 Escalation count linking to Gitea"]
  end
  subgraph Skillsprompts["Skills & prompts"]
    T46["46 Ferro base and Role default prompts"]
    T47["47 Owner skills"]
    T48["48 Planner skill"]
    T49["49 Implementer skills"]
    T50["50 Reviewer skill"]
  end
  subgraph Chat["Chat"]
    T51["51 Chatable Agents and first Chat Run over the API"]
    T52["52 Streaming chat UI"]
    T53["53 Idle timeout and resume in a fresh Workspace"]
    T54["54 Conversation list and history"]
    T55["55 ask_operator extension relayed over RPC"]
    T56["56 Question card UI"]
    T57["57 Chat Memory file, memory tool and prompt injection"]
    T58["58 Chat Memory editor in the UI"]
  end
  subgraph Release["Release"]
    T59["59 Manual real-model smoke test of the full flow"]
  end
  subgraph Reviewfollowups["Review follow-ups"]
    T61["61 Share only declared secrets into the Ferro"]
    T62["62 Agents are true Gitea Bot accounts"]
    T63["63 Provisioning isolates failing Agents"]
    T64["64 Host-to-Ferro end-to-end test"]
    T65["65 Ferromancer uses its own Gitea admin token"]
    T66["66 Ferro VM options: size, run cap and address"]
    T67["67 Deprovision removed Agents"]
    T68["68 Agents never hold repo admin"]
    T69["69 Narrow the backend's systemd rights"]
    T70["70 Sweep never blocks on a full Workspace pool"]
    T71["71 Converge Role teams only on drift"]
    T72["72 Gitea requires sign-in, and Agents are never adopted"]
  end
  T01 --> T02
  T03 --> T04
  T04 --> T05
  T03 --> T06
  T03 --> T07
  T06 --> T08
  T08 --> T09
  T09 --> T10
  T08 --> T11
  T05 --> T13
  T12 --> T13
  T08 --> T14
  T13 --> T14
  T08 --> T15
  T07 --> T16
  T14 --> T16
  T15 --> T16
  T63 --> T16
  T15 --> T17
  T17 --> T18
  T01 --> T19
  T02 --> T19
  T13 --> T19
  T02 --> T20
  T19 --> T20
  T60 --> T20
  T13 --> T21
  T14 --> T22
  T10 --> T23
  T14 --> T23
  T23 --> T24
  T23 --> T25
  T25 --> T26
  T14 --> T27
  T14 --> T28
  T14 --> T29
  T22 --> T30
  T24 --> T30
  T25 --> T30
  T14 --> T31
  T13 --> T32
  T14 --> T33
  T14 --> T34
  T14 --> T35
  T13 --> T36
  T05 --> T37
  T06 --> T38
  T37 --> T38
  T14 --> T39
  T38 --> T39
  T39 --> T40
  T40 --> T41
  T32 --> T42
  T40 --> T42
  T34 --> T43
  T39 --> T43
  T43 --> T44
  T28 --> T45
  T38 --> T45
  T15 --> T46
  T17 --> T47
  T17 --> T48
  T17 --> T49
  T17 --> T50
  T13 --> T51
  T38 --> T51
  T41 --> T52
  T51 --> T52
  T51 --> T53
  T52 --> T54
  T17 --> T55
  T51 --> T55
  T52 --> T56
  T55 --> T56
  T17 --> T57
  T51 --> T57
  T38 --> T58
  T57 --> T58
  T16 --> T59
  T30 --> T59
  T46 --> T59
  T47 --> T59
  T48 --> T59
  T49 --> T59
  T50 --> T59
  T02 --> T60
  T07 --> T61
  T08 --> T62
  T08 --> T63
  T04 --> T64
  T05 --> T64
  T07 --> T64
  T06 --> T65
  T03 --> T66
  T08 --> T67
  T10 --> T68
  T13 --> T69
  T14 --> T70
  T63 --> T70
  T63 --> T71
  T63 --> T72
  classDef done fill:#d4edda,stroke:#2e7d32,color:#1b5e20
  classDef ready fill:#dbeafe,stroke:#1d4ed8,color:#1e3a8a,stroke-width:2px
  class T01,T02,T03,T04,T05,T06,T07,T08,T09,T10,T12,T13,T14,T37,T61,T63,T68,T69,T70,T71,T72 done
  class T11,T15,T19,T21,T22,T23,T27,T28,T29,T31,T32,T33,T34,T35,T36,T38,T60,T62,T64,T65,T66,T67 ready
  linkStyle 49,50,51,66,69 stroke:#dc2626,stroke-width:3px
```
