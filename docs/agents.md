# Declare Agents in a Ferro

An Agent is a named entry under `services.ferromancer.agents`: a Role, a model, a prompt and skills, from which Runs start. This guide
covers how one is put together and what it can do. Install the Ferro first ([install.md](install.md)); a Ferro with no Agents is valid, so
you can add them one at a time.

[options.md](options.md) lists every option with its type, default and effect. This guide names an option for the reason that matters and
leaves the value to the reference. The vocabulary (Agent, Role, Run, Config Mirror) is in [GLOSSARY.md](../GLOSSARY.md).

The snippets of this guide are the files of [nix/examples/agents](../nix/examples/agents). Each file is a module that stands alone and
declares the providers it uses; a flake check evaluates each one as a host and checks that this page quotes them verbatim. Merge them
into your `ferro.nix`.

## One Agent of each Role

Every Agent states its `role`, `description` and `model`; the rest has defaults. The Agent's name is its Gitea account, so it is a valid Gitea
username, unique ignoring case, and differs from the Operator's username and from `org`.

```nix
{
  services.ferromancer = {
    providers.anthropic.apiKeyFile = "/run/secrets/ferro-anthropic-key"; # a file under secretsDir; the key never enters this config

    # Required once there is a reviewer: the Agent that resolves conflicts at the front of a Merge Queue. Any Role that pushes may hold it.
    merger = "builder";

    agents = {
      boss = {
        role = "owner"; # creates repositories and files PRDs
        description = "Turns the Operator's ideas into PRDs and creates the repositories they need.";
        model = "anthropic/claude-opus-5-5";
        thinking = "high";
        chat.enable = true; # the Operator talks the idea through with it
        prompt = ''
          Our products are small web services written in Rust. File each PRD as one issue, assigned to the planner.
        '';
      };

      plan = {
        role = "planner"; # plans and assigns; has no write access to code and cannot open pull requests
        description = "Breaks a PRD into small tickets and assigns each to an implementer.";
        model = "anthropic/claude-sonnet-5-5";
        reportsTo = "boss"; # shown in the Config Mirror and the web interface; grants nothing
      };

      builder = {
        role = "implementer"; # writes code and opens pull requests; never merges
        description = "Implements Rust tickets test-first.";
        model = "anthropic/claude-sonnet-5-5";
        dailyCostCap = 25; # USD per UTC day
        runTimeout = 3 * 60 * 60; # seconds
        maxConcurrentRuns = 2; # two Runs of this Agent at once, whatever the global cap allows
        prompt = ''
          Run `cargo test` and `cargo clippy` before every push.
        '';
        reportsTo = "boss";
      };

      reviewer = {
        role = "reviewer"; # reviews; never pushes and never merges
        description = "Reviews Rust pull requests against their ticket.";
        model = "anthropic/claude-sonnet-5-5";
        skills = [ { builtin = "code-review"; } ]; # the code lens: a reviewer of docs or design declares another, or none and names its focus in `description`
        tools.exclude = [ "edit" "write" ]; # no edit or write tool in its Workspace; the Role, not this, decides what it can change in Gitea
        reportsTo = "boss";
      };
    };
  };
}
```

## Roles: what each can do in Gitea

Gitea enforces the Role, not the prompt ([ADR 0002](adr/0002-roles-enforced-by-gitea.md)): a prompt that tells an Agent to merge its own work
changes nothing, since no Agent may merge, and Gitea's refusal is the edge of the Role, where the Agent Escalates. Choose the Role by the powers below.

| Role | Can | Cannot |
| --- | --- | --- |
| owner | Create repositories (the only Role that can), file issues, push branches and open pull requests (a docs change, say) | Push to `main`; merge |
| planner | File and assign issues, set blockers, read code | Open pull requests; push anything |
| implementer | Push feature branches, open pull requests, file issues | Push to `main`; merge |
| reviewer | Review pull requests: approve or request changes | Push to a pull request's branch: it requests the change, and the author's Rework makes it; merge |

- No Agent merges, and no one pushes to `main`: it changes when Ferromancer or the Operator merges ([ADR 0005](adr/0005-conflicts-resolved-unreviewed-in-the-merge-queue.md)).
  A pull request joins its repository's Merge Queue once every reviewer requested has approved it at its current head, with no review request open
  and none asking for changes, and every reviewer its ticket names has approved: Ferromancer reads the `## Reviewers` section of the ticket its description
  closes (`Closes #n`, as the `implement` skill does) and Escalates a pull request that is otherwise ready but lacks one of those approvals, naming the
  missing reviewers. A pull request with no ticket, or a ticket with no such section, joins on the requested reviewers alone. Each sweep Ferromancer merges the front of each queue, one pull request at a time per repository, in the order they
  were approved, as the Operator but without the admin override, so Gitea still requires a reviewer's approval. A push after the approval takes the
  pull request out of the queue until it is approved again. A front that conflicts with its base is resolved by the Merger (below); one that Gitea
  refuses for any other reason is Escalated, and the next one moves up. The Operator can merge without an approval (Gitea's admin override, "Merge without waiting for approval").
- A Ferro with no reviewer merges only what the Operator merges, and one with no owner can create no repository. Declare an Agent of each Role the work needs.
- `merger` names the Agent that resolves conflicts at the front of every Merge Queue: its Resolution merges the base into the pull request, and that
  commit merges without review ([ADR 0005](adr/0005-conflicts-resolved-unreviewed-in-the-merge-queue.md)). Only a reviewer's approval puts a pull
  request in a queue, so the option is required once a reviewer is declared, and a Ferro with no reviewer, or no Agents, may leave it unset. Being
  the Merger is not a Role and grants nothing in Gitea. A Resolution pushes to the pull request's branch with the rights of the Merger's Role, so any
  Role that pushes may hold it, an owner or an implementer; the build fails for a planner or a reviewer, or for a name that is not an Agent.
- A **Resolution** is a Task Run of the Merger with the trigger `resolve`, started when the front of a Merge Queue conflicts with its base. Like any Task Run it
  takes a Claim, waits for the Merger's cap, pause and health (the repository's queue waits with it), and costs against the Merger's daily cap. Its Workspace is the
  pull request's approved head, and its `resolve` skill (a default skill of the Merger, beside its Role's) merges the base into it, resolves each conflict so that both
  sides' intent survives, runs the full suite, makes one merge commit and pushes it plain, then comments what it resolved. While it runs, Ferromancer merges
  nothing else in that repository. When it ends `succeeded`, Ferromancer acts at once: it merges the pull request if the commit passes its check, and hands it back
  to its author if the Merger pushed nothing or the check rejected the commit (the base moving since is an Escalation). A failed or timed-out Resolution is Escalated;
  an interrupted or cancelled one starts again. If the Merger had already pushed (the backend restarted, the Operator cancelled it, or the Merger ran out of usage), the sweep
  finds that Resolution unsettled and acts on it exactly as above: the pull request has no Claim and its approval is of the commit before its head, and it is told from an
  author's own push after approval, which stays out of the queue, by its latest Run being a `resolve` Run that is over and its head being a merge commit on the approved
  head that the Merger itself committed while that Run lasted. It stays at the front of its queue meanwhile.
- A **Hand-back** is how the Merger returns a pull request it cannot resolve without a decision: keeping both sides would change what either does, the fix needs an edit in
  a file that merged cleanly, or the suite stays red within the conflicted files. The `resolve` skill comments the decision and pushes nothing; Ferromancer then dismisses
  every standing approval as the Operator, with a message that links the Merger's last comment (or quotes the check's rejection of its commit, which stays on the branch).
  The pull request has no approval, so it leaves the queue and the next moves up. Its author's Rework starts as after a request for changes, and counts toward the same
  cap: the `implement` skill merges the base, makes the change, and asks for review again itself (the ticket's `## Reviewers` in their order, or the earlier approvers).
  The Hand-back is read from the dismissal in Gitea's timeline and the cycles from the Runs table, so a restart loses nothing. The Merger is trusted with exactly one thing: a merge commit of the base into the approved head that changes nothing beyond the
  conflicted files merges without review. Ferromancer checks that and does not trust the prompt: a commit that adds anything else, or any second commit, is not merged.
- `reportsTo` names another Agent for display, in the Config Mirror and the web interface. It grants nothing: it changes no Role and
  no Agent's work. It must name a declared Agent and form no cycle, or the build fails.
- `title` is an optional job name such as "Lead planner", shown under the Agent's name in the web interface (the Role when there is none). It is display-only
  and grants nothing: it is not a Role.

## Prompts: three layers

A Run's system prompt is three layers, in this order: Ferromancer's base prompt (the rules every Run needs, with the Operator's name and the org filled in),
the Role's prompt (what the Role does and hands over), and the Agent's own `prompt`. The Agent's prompt comes last and holds only what is
specific to this Agent: the stack, the conventions, the commands to run. Leave out what the two before it already say: the Gitea
conventions, the hand-over and Escalation rules, and the Role's job. Repeating them only gives the Agent two versions of one rule.

## Skills

Every Agent has the `ferro` skill, which explains how the Ferro works (the `gt` recipes, the Workspace, the glossary), and the
`coding-standards` skill, a page per language (Rust, devenv) of preferred patterns and anti-patterns for writing, reworking or reviewing code, or for filing work for those who do. No option adds or removes either, and declaring one under `skills` is an error. Each Role adds default skills, so an Agent of that Role needs no declaration for them:

| Role | Default skills |
| --- | --- |
| owner | `grill-with-docs`, `to-spec`, `domain-modeling` |
| planner | `to-tickets` |
| implementer | `implement`, `tdd` |
| reviewer | `review` |
| the Merger (`merger`), whatever its Role | `resolve`, beside the Role's |

`review` is how every reviewer works: it reads the pull request and its ticket, checks the ticket's acceptance criteria, and submits a formal review; Ferromancer merges. What it looks for comes from **lens** skills. `code-review` is the lens for code (documented standards, the `coding-standards` page of each language the diff touches, the smell baseline and the repository's checks; a broken page rule blocks like a documented standard), and a reviewer has it only when declared, as above. A reviewer of docs, design or security declares a lens skill of its own, or none and names its focus in `description`.

`skills` adds more. Each entry has exactly one source:

- `builtin`: a skill Ferromancer ships, by name. Use it to give one Role's skill to another Role, say `code-review` to an implementer. The
  names are listed under `skills` in the reference.
- `github`: a skill fetched from a repository at a pinned `rev`, checked against `hash`. `path` is the skill's own directory, the one that
  holds `SKILL.md`; empty means the repository root. The skill is fetched at build time, so a Run never needs the network to load it. A wrong
  `hash` fails the build, and the error prints the hash that is right: put `sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=` in its place, build once, and copy the correct one.
- `inline`: a skill written in the config, `name` and the whole `SKILL.md`, frontmatter included.

A Run loads a skill by reading its `SKILL.md`, with `read` or, when `read` is excluded, with `bash`. Pi offers the skills while either
tool is selected, so excluding `read` alone hides nothing; excluding both hides every skill, `ferro` and `coding-standards` included.

## Extensions, MCP servers and tools

Every Agent gets the default extensions (`defaultExtensions.exclude` leaves some out):

| Extension | What an Agent gets |
| --- | --- |
| `todo` | The `todo` tool |
| `web-search` | The `web_search` tool, only when `webSearch.apiKeyFile` is set; without that key no Agent has it |
| `web-fetch` | The `web_fetch` tool |
| `mcp` | Pi's MCP client, idle until `mcpServers` has an entry |

The `subagent` tool, which starts child Pi processes on the Agent's model, is off unless `subagent.enable` is set. Using it is not
recommended: each child multiplies a Run's cost, and their spend counts toward the Agent's `dailyCostCap`. Leave it off unless an Agent's
work cannot be done without it.

A Chat Run also has `ask_operator`, to put a question to the Operator, and `memory`, which keeps notes that the Agent's next
Conversation starts with. No option removes them, and a Task Run has neither.

`extensions` adds Pi packages, from `npm` (name, exact version, tarball hash) or `git` (url, rev, hash). They are fetched at build time and
loaded as they are, never installed, so a package that declares runtime `dependencies` fails the build. Pick a package that bundles its code.

`mcpServers` declares MCP servers by name. A Run holds only two keys: its provider key and, when `webSearch.apiKeyFile` is set, the search
key. A server that needs a key of its own therefore cannot work, so declare only servers that need none. The settings land in the Nix store, which
every user of the host can read, so they carry nothing secret either. A stdio server's command must exist in the guest or the Nix store, since nothing
is installed at Run time.

```nix
{
  services.ferromancer = {
    providers.anthropic.apiKeyFile = "/run/secrets/ferro-anthropic-key";
    webSearch.apiKeyFile = "/run/secrets/ferro-brave-key"; # without it no Agent has `web_search`

    agents.researcher = {
      role = "implementer"; # already has implement and tdd, beside the `ferro` skill every Agent has
      description = "Implements tickets that need research first.";
      model = "anthropic/claude-sonnet-5-5";

      skills = [
        { builtin = "code-review"; } # a skill Ferromancer ships
        { # a skill from GitHub, pinned to a commit and a hash
          github = {
            owner = "mattpocock";
            repo = "skills";
            rev = "abeeaf95660ba9e8b7c753eb38f441ca707a8823";
            hash = "sha256-fc5+qmchp1IQ/rQP1olWKC1eC4VdYhaB7YYzC3+JBe0=";
            path = "skills/engineering/diagnosing-bugs";
          };
        }
        { # a skill written here
          inline = {
            name = "changelog";
            text = ''
              ---
              name: changelog
              description: Add the entry for a change to CHANGELOG.md. Use before opening a pull request.
              ---
              Add one line under "Unreleased" in CHANGELOG.md: what changed for a user, not how.
            '';
          };
        }
      ];

      extensions = [
        { npm = { name = "pi-simplify"; version = "0.2.3"; hash = "sha256-mvDSWO1KaVWqm7eWYwu3kcppepcqgw2t4wffp2WkUZg="; }; }
      ];

      # A server that needs no key of its own: a Run holds only the provider key and the search key.
      mcpServers.docs = {
        url = "https://docs.example.com/mcp";
        description = "The product documentation.";
      };
    };
  };
}
```

`tools.exclude` takes away Pi's built-in tools by exact name (`read`, `bash`, `edit`, `write`), and it shapes only the Workspace. `bash` also
writes files, so excluding `edit` and `write` does not make an Agent read-only. What an Agent can change in the Ferro is its Role's
([Roles](#roles-what-each-can-do-in-gitea)): Gitea decides, whatever tools the Agent has. Every Run works through `gt` in `bash`, so keep
`bash` for any Agent that hands over or Escalates.

## Providers and models

`model` is `<provider>/<model id>`. The provider is a name under `providers`, which also holds the key file; the model id is everything after
the first `/`, so it may contain slashes. An Agent whose provider is not declared fails the evaluation, naming the Agent.

- **A built-in provider**: use Pi's own name for it (`anthropic`, `openai`, `deepseek`, `openrouter` and the rest of Pi's catalogue) and a model
  id from that provider's list. Declare the provider with its `apiKeyFile`. An id that Pi does not list for the provider leaves the Agent
  unhealthy (see Health below).
- **A built-in provider through a proxy**: add `baseUrl` alone. Requests go there, and the model ids stay the provider's.
- **A provider of your own**: add `baseUrl` and `api`, the protocol the endpoint speaks (`openai-completions`, `openai-responses`,
  `anthropic-messages` or `google-generative-ai`). Ferromancer declares the Agent's model for Pi, so any model id the endpoint serves
  works, and the Agent has no check on it beforehand.

`thinking` sets the reasoning level (`off` to `max`). More thinking costs more tokens. Leave it unset for Pi's default, `medium`, which
suits models without thinking support.

```nix
{
  services.ferromancer = {
    # A built-in provider through a proxy: `baseUrl` alone changes where its requests go.
    providers.anthropic = {
      apiKeyFile = "/run/secrets/ferro-proxy-key";
      baseUrl = "https://llm-proxy.example.com";
    };

    # A provider of your own: `baseUrl` with the `api` it speaks. The name `local` is the `<provider>` in an Agent's `model`.
    providers.local = {
      apiKeyFile = "/run/secrets/ferro-local-key";
      baseUrl = "http://inference.example.com:8000/v1";
      api = "openai-completions";
    };

    agents.local-builder = {
      role = "implementer";
      description = "Implements small tickets on a self-hosted model.";
      model = "local/qwen/qwen3-coder-30b"; # provider `local`; the model id is everything after the first `/`
      thinking = "off"; # a model without reasoning ignores a level, but off says so
      runTimeout = 4 * 60 * 60; # a local model is slow
    };

    merger = "local-builder"; # a reviewer is declared below, so a Merger is required

    agents.proxied-reviewer = {
      role = "reviewer";
      description = "Reviews pull requests on Claude, through the proxy.";
      model = "anthropic/claude-sonnet-5-5";
    };
  };
}
```

An endpoint that serves no key still needs an `apiKeyFile`, holding any placeholder.

## Limits

The defaults and effects of [`dailyCostCap`](options.md#servicesferromanceragentsnamedailycostcap), [`runTimeout`](options.md#servicesferromanceragentsnameruntimeout), [`maxConcurrentRuns`](options.md#servicesferromanceragentsnamemaxconcurrentruns),
[`vm.maxConcurrentRuns`](options.md#servicesferromancervmmaxconcurrentruns) and `chat.enable` are in the reference. What it leaves out:

- A paused Agent starts no Task Run and no Chat Run. `agent unpause <name>` on the web interface's command line (or the unpause button on the Agent's note) lets it spend a full cap again from that moment.
- A Run that times out loses whatever it has not pushed or commented on, with its Workspace.
- An Agent out of usage (its provider's rate limit, quota or subscription limit, once Pi's retries are spent) is paused until the provider said
  its usage resets, or for 30 minutes when it did not say. Its Run is `interrupted`, so the item runs again once the pause ends. Any other
  provider error fails the Run, with the error as its reason.
- Both concurrency caps hold at once: the global cap counts every Agent's Runs, an Agent's own cap only its own, and a Run starts only
  under both. Over either cap a Task Run waits for a slot, while a message in a Conversation is refused: with HTTP 429 over the Agent's own
  cap, and with HTTP 503 when the global cap leaves no Workspace free. The Operator sends it again once a Run has ended.
- Raise `vm.vcpu`, `vm.memory` and `vm.workspacesSize` with the global cap ([install guide](install.md#4-size-the-ferro)).

## What every Agent can read

The Config Mirror is a Gitea repository, `config` in the org, which every Agent can read. It is regenerated from this config on every pass
and publishes, for every Agent: its Role, description, who it reports to, its skills, its excluded tools, its model, its thinking level,
its limits, whether it can chat, and its prompt. A Planner chooses an assignee by reading these pages, so write the description as the
line that tells a Planner when to pick this Agent.

Rust builds share one cache (sccache) across every Run, so what one Agent's Run compiled another Agent's Run links, a Reviewer's included.
A Run can write into that cache, and so can put a compiled artifact there that a later Run uses unseen.

**Keep secrets out of `prompt` and `description`.** Every Agent can read every other Agent's. Secrets belong in the files that
[`secretsDir`](options.md#servicesferromancersecretsdir) describes. The Config Mirror holds no key, no key file path and no token.

## Health

An Agent is unhealthy when Ferromancer cannot make its Runs work: its provider's key file is missing or empty, its model is not one the
provider lists, or its Gitea account could not be set up. An unhealthy Agent starts no Task Run and starts no Chat Run (the web interface answers
409), and the others keep working. The Operator sees it as `broken` in the web interface's tree and its `agents` list, and the Agent's note shows the
reason. The sweep retries an unhealthy Agent, so it recovers once its cause is fixed. A key file reaches the VM when the Ferro
starts, so after adding one, restart `microvm@ferro`.

Done when the host builds with the Agents (`nix eval --raw .#nixosConfigurations.myhost.config.system.build.toplevel.drvPath`, as in the
install guide) and, after `nixos-rebuild switch`, each Agent shows `healthy` in the web interface's `agents` list.
