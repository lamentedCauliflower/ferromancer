# Spec: Ferromancer documentation

Status: ready-for-agent

## Problem Statement

Two kinds of agent need to understand a Ferro, and neither has what it needs.

**An external agent writing a NixOS config** for an Operator has only the README. The README covers the dev VM and testing, but not the real install: the NixOS host module, the microvm.nix input, `address` and `port`, secrets under `secretsDir` (for example from sops-nix), and VM sizing. The module's option descriptions are good reference, but they only live in the Nix source. One of them points at the source ("asserted below"), which means nothing to a reader of a reference. Nothing explains how an Agent's prompt is layered or what each Role's default skills are. Nothing warns that an Agent's prompt and description are published to every other Agent.

**An Agent's Run inside a Ferro** gets the base prompt, its Role prompt and the Config Mirror. The Config Mirror lists Agents, Roles, descriptions, skills and prompts. Nothing tells a Run:
- its own limits: model, daily cost cap, Run timeout, concurrency, whether it is chatable;
- the Ferro's values: Gitea root URL, org, the global cap, chat idle time, transcript retention, disk sizes;
- what its Workspace offers: `gt` is the Gitea CLI, nix, devenv and containers are present, no sudo, the network's reach, a Workspace on disk that is wiped when the Run ends.

The how-to for handing over, Escalating and setting blockers is in the base prompt, so it is paid for on every turn. The built-in `ferro-placeholder` skill is an empty stub. The base prompt also steers by prohibition in places where a positive instruction would work better.

## Solution

**For the external agent:** the README becomes a short entry point with a map of the docs. It gives one line per branch: install on a NixOS host, try it locally, declare an Agent, look up an option. Behind it:
- **Install guide**: installing the host module. Each step ends on a checkable state.
- **Dev VM guide**: moved out of the README.
- **Agents guide**: writing Agents.
- **Options reference**: every `services.ferromancer.*` option, generated from the module and committed. A flake check keeps it current.
- **Testing guide**: moved out of the README, for contributors.

Every Nix snippet in these docs is a real file that a flake check evaluates.

**For the Agents of a Ferro:** each kind of information goes where its variability puts it.
- **Base prompt**: the rules every Run must know, as now, stated positively. It points to the Config Mirror files and to the `ferro` skill.
- **Config Mirror**: values that vary per Ferro, generated from Nix. A new `ENVIRONMENT.md` holds the Ferro-wide values. Each Agent's own page gains its limits.
- **`ferro` skill**: replaces `ferro-placeholder` and is part of every Agent's skills. It holds the fixed how-to: `gt` recipes, Workspace facts and tooling, and the whole glossary, built from the repo's glossary.

Agents get the rules of the game, not the machinery. Every doc follows the writing-for-agents discipline: wording that triggers each pointer, one source of truth, positive instructions, and nothing that copies what one command finds.

## User Stories

### External agent: installing a Ferro

1. As an external agent writing an Operator's NixOS config, I want the README to say in one line per branch where to go, so that I reach the install guide without reading the dev VM and testing material.
2. As an external agent, I want an install guide for the NixOS host module, so that I can add Ferromancer to a real host and not only run the dev VM.
3. As an external agent, I want the install guide to show the flake inputs to add (Ferromancer and what it needs from microvm.nix), so that my host flake evaluates.
4. As an external agent, I want to know which options are required (`address`, the Operator account) and why, so that I fill them in rather than discovering them from an eval error.
5. As an external agent, I want to know that `address` ends up in Gitea's root URL and in every clone URL, so that I set it to the name the Operator and Agents actually use.
6. As an external agent, I want the secrets layout explained (every secret file lives under `secretsDir`, a missing one is allowed, a store path is refused), so that no secret reaches the Nix store.
7. As an external agent, I want a worked sops-nix example for the Operator password and a provider key, so that I wire secrets the usual NixOS way.
8. As an external agent, I want VM sizing guidance (vCPU, memory, the 2048 MiB qemu hang, the three volume sizes and what fills each), so that I size the Ferro for its host.
9. As an external agent, I want each install step to end on a state I can check (the host config evaluates, the rebuild succeeds, Gitea answers at `/gitea/`, the Operator can sign in), so that I know when each step is done.
10. As an external agent, I want the guide to say that a Ferro with zero Agents is valid, so that I can bring up Gitea first and add Agents later.
11. As an external agent, I want the host requirements stated (NixOS, KVM), so that I don't try to install on a host that can't run it.

### External agent: declaring Agents

12. As an external agent, I want an Agents guide explaining how the base prompt, the Role prompt and an Agent's own prompt are layered, so that the Agent's prompt holds only what is specific to it.
13. As an external agent, I want each Role's default skills listed, so that I don't redeclare them.
14. As an external agent, I want the three skill sources explained (GitHub with a hash, built-in, inline), so that I pick the right one.
15. As an external agent, I want extensions and MCP servers explained, including that runtime dependencies are refused, so that the build doesn't fail on me.
16. As an external agent, I want providers and models explained, including custom endpoints, so that I can put an Agent on any provider Pi supports.
17. As an external agent, I want the per-Agent limits (daily cost cap, Run timeout, concurrency, chat) explained with their effect, so that I can bound spend.
18. As an external agent, I want what each Role can and cannot do in Gitea summarised, so that I assign the right Role.
19. As an external agent, I want a warning that an Agent's prompt and description are visible to every Agent through the Config Mirror, so that I never put a secret in them.
20. As an external agent, I want to know that `reportsTo` is display-only, so that I don't expect it to grant anything.

### External agent: reference

21. As an external agent, I want a committed reference for every `services.ferromancer.*` option (type, default, description), so that I can read it through a forge or a web fetch without running Nix.
22. As an external agent, I want each option description to state its effect, its unit and the reason for its default, so that I can choose a value without reading the module source.
23. As an external agent, I want the reference to leave out the guest's internal options, so that I only see what I am meant to set.
24. As an external agent, I want every example in the docs to be a file the test suite evaluates, so that I can trust that copying one works.
25. As an external agent trying Ferromancer locally, I want the dev VM guide in its own page, so that the README stays a map.

### Agents of a Ferro: rules

26. As an Agent in a Run, I want the base prompt to tell me where my limits and the Ferro's values are, so that I can look them up when they matter.
27. As an Agent, I want the base prompt's rules stated as what to do ("a refusal from Gitea means Escalate"), so that the banned behaviour isn't the one I keep in mind.
28. As an Agent, I want the base prompt to keep only the rules every Run needs, so that how-to material doesn't cost context on every turn.
29. As an Agent, I want the Role prompts to state positively what I do, so that they steer the same way the base prompt does.
30. As an Agent, I want the docs to tell me the consequences of my actions (I am not restarted on an item until someone else changes it), not the scheduler's internals, so that I act correctly without being tempted to game the scheduler.

### Agents of a Ferro: the Config Mirror

31. As an Agent, I want an `ENVIRONMENT.md` in the Config Mirror with the Gitea root URL and org, so that I use the right addresses.
32. As an Agent, I want `ENVIRONMENT.md` to show the global Run cap, chat idle time and transcript retention, so that I know the Ferro's limits.
33. As an Agent, I want `ENVIRONMENT.md` to show the volume sizes, so that I know how much I can build or download before Runs fail.
34. As an Agent, I want my own page in the Config Mirror to show my model, thinking level, daily cost cap, Run timeout, concurrency and whether I am chatable, so that I can plan work that fits.
35. As a Planner choosing whom to assign, I want every Agent's page to show its limits and model, so that I give heavy tickets to Agents that can afford them.
36. As an Agent, I want the Config Mirror to hold no keys, key file paths or tokens, so that reading it is always safe.
37. As an Agent, I want the Config Mirror generated from the Ferro's Nix config on every pass, so that what I read is never stale.

### Agents of a Ferro: the `ferro` skill

38. As an Agent, I want a `ferro` skill whose description names the moments to load it (handing over, Escalating, setting blockers, reading the Config Mirror, an unclear Ferro term, needing what the Workspace has), so that I load it exactly when it helps.
39. As an Agent, I want the `ferro` skill to have `gt` recipes for handing over, Escalating, adding and removing blockers, and reading the Config Mirror, so that I do them correctly the first time.
40. As an Agent, I want to be told that `gt` is the Gitea CLI, so that I don't mistake it for an unrelated tool.
41. As an Agent, I want to know that my Workspace is wiped when my Run ends, and is disk shared with every running Run, so that I push and comment everything that must survive.
42. As an Agent, I want to know that nix and devenv are present, and how to use them in a Workspace, so that I can build and test projects that use them.
43. As an Agent, I want to know how to run containers in a Workspace (rootless, compose), so that I can run integration tests.
44. As an Agent, I want to know I have no sudo, so that I don't spend turns trying.
45. As an Agent, I want to know what the network reaches (Gitea at its root URL, and whether the internet is reachable), so that I plan downloads and fetches accordingly.
46. As an Agent, I want the whole Ferro glossary in the `ferro` skill, so that I understand terms like Runnable, Rework and Escalation exactly as Ferromancer means them.
47. As an Agent, I want the glossary in the skill built from the repo's glossary, so that it never drifts from the vocabulary the rest of Ferromancer uses.
48. As an Operator, I want the `ferro` skill to be part of every Agent's skills, with no option able to remove it, so that every Agent knows how its Ferro works.
49. As an Agent, I want the skill to carry only what I can't find by looking, so that it stays short and current.

### Operator

50. As an Operator, I want the docs written for agents first, without a separate human tutorial, so that there is one set of docs to keep current.
51. As an Operator, I want the testing guide moved out of the README, so that contributors find it and external agents don't wade through it.
52. As an Operator, I want the options reference check to fail whenever an option changes and the reference isn't regenerated, so that the reference never goes stale.

## Implementation Decisions

### External docs

- **README** shrinks to what a Ferro is, plus a map of the docs with one line per branch. Its dev VM and testing material moves to their own pages, and the README keeps no copy.
- **Options reference** is generated with `nixosOptionsDoc` from the host module's `services.ferromancer.*` options only. The guest's internal options are left out. It is committed as Markdown in the docs folder.
- **Option descriptions** get one editorial pass for an outside reader: each states its effect, its unit and why the default is what it is. No source-relative wording ("below"), no ticket numbers. No lint: one description breaks the bar today.
- **Install guide** covers the host module end to end. Each step ends on a checkable criterion. Snippets are included from or linked to real files.
- **Agents guide** covers:
  - prompt layering;
  - the Role default skills;
  - skill sources, extensions, MCP servers, providers and models;
  - the per-Agent limits;
  - each Role's Gitea powers;
  - `reportsTo`;
  - the Config Mirror visibility warning.
- **No external-agent skill.** The README map is the only pointer. Add a skill when an external agent is seen missing the docs.

### Agents of a Ferro

- **Split by what varies:**
  - Values that vary per Ferro go in the Config Mirror, generated from Nix.
  - Fixed facts go in the `ferro` skill.
  - Rules every Run needs stay in the base prompt.
  - Nothing is stated in two of these.
- **Config Mirror additions** (same generator, same regeneration on every pass):
  - `ENVIRONMENT.md`: Gitea root URL, org, the global concurrent-Run cap, chat idle time, transcript retention days, and the state, Workspaces and Nix store volume sizes.
  - Each `agents/<name>.md` gains: model, thinking level, daily cost cap, Run timeout, per-Agent concurrency, chatable.
  - Still never a key, a key file path or a token.
- **How a Run reaches the mirror:** the base prompt tells it to read `ENVIRONMENT.md` and its own Agent page in the `config` repo with `gt` when it needs them. Workspaces are not seeded with a mirror clone.
- **`ferro` skill:**
  - It replaces `ferro-placeholder` and joins every Role's default skills.
  - It is built into every Agent's bundle regardless of any exclusion option.
  - Its glossary is the repo's glossary file, copied whole at build time, never a hand-kept subset.
  - Description (the pointer), to refine once the body exists: *"ferro: how this Ferro works. Use when handing over, Escalating, setting blockers, or reading the Config Mirror with gt; when a Ferro term is unclear; or when you need what the Workspace has (nix, devenv, containers, network)."*
  - The body holds: `gt` recipes (hand over, Escalate, blockers, read the mirror); Workspace facts (disk shared by all Runs, wiped at end, no sudo, network reach); tool use (nix, devenv, rootless containers); and the glossary. It lists only what an agent wouldn't find by looking. Generic tools aren't listed.
- **Base prompt pass:**
  - Add the mirror pointer and the skill pointer.
  - Move the Gitea-conventions how-to into the skill and keep the rules: one assignee who acts next, native blockers, `Closes #n`.
  - Restate negations positively. A prohibition stays only as a hard guardrail, paired with the positive target.
- **Role prompts:** the negation pass only.
- **Depth:** rules and their consequences, not machinery. The glossary's Claim and Runnable entries ship as definitions; no other doc explains sweep timing or Claims.

### Glossary

- The Config Mirror entry now reads that Agents read the Ferro's Agent configuration and its environment (limits, addresses) through it. No other term changed.

### Order

1. The options reference and the description pass come first, because the install and Agents guides link to the reference.
2. The Config Mirror additions come before the base prompt pass, because the base prompt points at them.
3. The `ferro` skill also comes before the base prompt pass, because the how-to moves into it.

## Testing Decisions

- Tests check what a reader or a Run observes: the files a Run can read, the mirror's content and the reference's currency. The prose is not tested, beyond its snippets evaluating.
- **Nix eval assertions** (the existing assertion check in the flake, the cheapest tier) cover:
  - the mirror's content from a sample config: the `ENVIRONMENT.md` values, and each Agent page's limits;
  - the mirror holding no secret file path;
  - the `ferro` skill being in every Role's bundle, staying there under every exclusion option;
  - every doc snippet file evaluating with no failing assertion.

  Prior art: the dev VM example is already evaluated this way, and so are the refused-secret-path cases.
- **Options staleness check** (the one new check): it regenerates the reference and fails if it differs from the committed file, naming the command that regenerates it.
- **Boot VM check:** the existing skill listing in the boot check gains one assertion that a Run sees the `ferro` skill and can read `ENVIRONMENT.md` from the mirror, both from inside its Workspace.
- **Scenario tier:** unchanged. The mirror's regeneration and repair are already covered there, and the new files ride the same path.

## Out of Scope

- A human tutorial or narrative guide for Operators.
- An installable skill for external agents.
- Contributor docs beyond moving the testing material out of the README.
- Explaining scheduler internals (sweep timing, Claims, the full Runnable conditions) anywhere but the glossary.
- Seeding Workspaces with a clone of the Config Mirror.
- A lint for option descriptions.
- Rewriting the Role prompts beyond the negation pass, and changing the built-in flow skills (to-spec, to-tickets, implement, tdd, code-review).

## Further Notes

- Written with the writing-for-agents discipline: context pointers, one source of truth, environment over cache, positive instructions. Apply it to every page and to the skill.
- One fact for the skill's ticket to establish: whether a Run reaches the internet, and through what (Runs are networked with pasta).
- The vocabulary is in the repo's glossary; architectural decisions are in ADRs 0001–0004. ADR 0002 (Roles enforced by Gitea) is the source for the Agents guide's Role summary.
