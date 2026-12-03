# The shape of one `agents.<name>`; shared by the host and guest modules.
{ lib }:
let
  opt = type: description: lib.mkOption { inherit type description; };
  str = lib.types.str;
  # A source is one tagged attribute, e.g. `{ npm = { name = ...; version = ...; hash = ...; }; }`.
  tag = lib.types.attrTag;
  # The names a `builtin` skill can take: the directories of nix/skills, but `ferro` and `coding-standards`, which every Agent has already.
  builtinSkills = lib.attrNames (lib.filterAttrs (n: t: t == "directory" && n != "ferro" && n != "coding-standards") (builtins.readDir ./skills));
in
lib.types.submodule {
  options = {
    role = lib.mkOption {
      type = lib.types.enum [ "owner" "planner" "implementer" "reviewer" ];
      description = "The Agent's Role, which sets what its Gitea account may do; Gitea enforces it, so a prompt cannot widen it. No default: every Agent states its Role.";
    };
    description = lib.mkOption { type = lib.types.str; description = "One line on what this Agent is for, shown in the web interface and in the Config Mirror, so every Agent can read it. Keep secrets out of it: they go in a file under `services.ferromancer.secretsDir`, named by `providers.<name>.apiKeyFile`, `webSearch.apiKeyFile` or `operator.passwordFile`."; };
    model = lib.mkOption {
      type = lib.types.str;
      example = "anthropic/claude-sonnet-5-5";
      description = "The model the Agent's Runs use, as `<provider>/<model id>`. The provider must be declared in `services.ferromancer.providers`, and everything after the first `/` is the model id, which may itself contain `/`. No default: models differ in price and ability.";
    };
    thinking = lib.mkOption {
      type = lib.types.nullOr (lib.types.enum [ "off" "minimal" "low" "medium" "high" "xhigh" "max" ]);
      default = null;
      description = "How much the model reasons before it answers, in Pi's levels (`off` is none, `max` the most). More thinking costs more tokens. Null leaves Pi's own default, `medium`, so a model without thinking support works unchanged; a model that has none ignores any value.";
    };
    prompt = lib.mkOption {
      type = lib.types.lines;
      default = "";
      description = "The Agent's own system prompt, as Markdown. It is appended after Ferromancer's base prompt and the Role's prompt, so it holds only what is specific to this Agent. It is readable by every Agent through the Config Mirror, so a secret goes in a file under `services.ferromancer.secretsDir`, named by `providers.<name>.apiKeyFile`, `webSearch.apiKeyFile` or `operator.passwordFile`. Empty by default: the base and Role prompts are enough to start.";
    };
    tools.exclude = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "bash" ];
      description = "Exact names of Pi's built-in tools to take away from this Agent (`read`, `bash`, `edit`, `write`). Empty by default: an Agent has all four.";
    };
    skills = lib.mkOption {
      type = lib.types.listOf (tag {
        github = opt (lib.types.submodule { options = {
          owner = opt str "GitHub user or organisation that owns the repository.";
          repo = opt str "Repository name.";
          rev = opt str "Commit (or tag) to fetch. Pin a commit so the skill only changes when you change it.";
          hash = opt str "Nix hash (SRI, `sha256-...`) of the fetched source. A wrong hash fails the build, and the error shows the right one.";
          path = lib.mkOption { type = str; default = ""; description = "The skill's directory in the repository; empty is its root."; };
        }; }) "A skill fetched from a GitHub repository at a pinned commit.";
        builtin = lib.mkOption { type = str; description = "A skill Ferromancer ships, by name: ${lib.concatStringsSep ", " builtinSkills}."; };
        inline = opt (lib.types.submodule { options = {
          name = opt str "Skill name, the name of its directory in the Agent's skills.";
          text = opt lib.types.lines "The whole SKILL.md, frontmatter included.";
        }; }) "A skill written in the config itself.";
      });
      default = [ ];
      example = [ { builtin = "code-review"; } { inline = { name = "hi"; text = "---\nname: hi\ndescription: Say hi\n---\nSay hi."; }; } ];
      description = "Skills the Agent's Runs can load, besides `ferro`, which explains how the Ferro works, and `coding-standards`, which holds the preferred patterns and anti-patterns of each language and is for writing, reworking and reviewing code, and for filing work for those who do (every Agent has both; declaring either is an error), and its Role's default skills (owner: grill-with-docs, to-spec, domain-modeling; planner: to-tickets; implementer: implement, tdd; reviewer: review, which reviews through the lens skills the Agent declares, such as `code-review` for code; and `resolve` for the Merger, whatever its Role), which need no declaring. Each entry is exactly one of `github`, `builtin` or `inline`. GitHub skills are fetched at build time with the given hash, so a Run never needs the network to load one. Empty by default: the Role's skills are enough to start.";
    };
    extensions = lib.mkOption {
      type = lib.types.listOf (tag {
        npm = opt (lib.types.submodule { options = {
          name = opt str "Package name on npm, scope included (`@scope/name`).";
          version = opt str "Exact version to fetch.";
          hash = opt str "Nix hash (SRI, `sha256-...`) of the package's tarball. A wrong hash fails the build, and the error shows the right one.";
        }; }) "A Pi package fetched from the npm registry.";
        git = opt (lib.types.submodule { options = {
          url = opt str "URL of the Git repository.";
          rev = opt str "Commit to fetch.";
          hash = opt str "Nix hash (SRI, `sha256-...`) of the checkout. A wrong hash fails the build, and the error shows the right one.";
        }; }) "A Pi package fetched from a Git repository.";
      });
      default = [ ];
      description = "Pi packages loaded into every Run of this Agent, in addition to the default extensions. Each entry is exactly one of `npm` or `git`. They are fetched at build time with the given hash and loaded as they are, never installed, so the build refuses a package that declares runtime `dependencies`. Empty by default.";
    };
    defaultExtensions.exclude = lib.mkOption {
      type = lib.types.listOf (lib.types.enum [ "mcp" "todo" "web-search" "web-fetch" ]);
      default = [ ];
      example = [ "web-search" ];
      description = ''
        Default extensions to leave out of this Agent. Every Agent has the rest, in Task and Chat Runs; the default is to leave none out.
        `mcp` is Pi's built-in MCP client, `todo` the `todo` tool, `web-search` the Brave `web_search` tool (usable only when
        `services.ferromancer.webSearch.apiKeyFile` is set) and `web-fetch` the `web_fetch` tool. The `subagent` tool is off unless
        `subagent.enable` is set. More extensions go in `extensions`.
      '';
    };
    mcpServers = lib.mkOption {
      type = lib.types.attrsOf (lib.types.attrsOf lib.types.anything);
      default = { };
      example = lib.literalExpression ''{ files = { command = "''${pkgs.mcp-server-filesystem}/bin/mcp-server-filesystem"; args = [ "/workspace" ]; }; docs.url = "https://example.com/mcp"; }'';
      description = ''
        MCP servers for Pi's built-in MCP client, by name. Each value is a server entry as Pi's MCP documentation writes it:
        `command` and `args` for a stdio server, `url` for an HTTP one, plus the optional `env`, `headers`, `timeout`, `exposure` and `description`.
        None by default: MCP is present but idle. A stdio server's command must already exist in the guest or the Nix store, because nothing
        is installed at Run time; it runs with the same limits as `bash`. `''${VAR}` in `env` and `headers` reads the Run's
        environment, which holds only the provider key (`FERRO_API_KEY`) and the Brave key (`BRAVE_SEARCH_API_KEY`, when `services.ferromancer.webSearch.apiKeyFile` is set); Ferromancer hands a Run no other key to pass on, so a server that needs a key of its own is not supported. The values land in the Nix store, which every user of the host can read, so put only non-secret settings in them. Ignored when `mcp` is in `defaultExtensions.exclude`.
      '';
    };
    dailyCostCap = lib.mkOption {
      type = lib.types.nullOr lib.types.number;
      default = 10;
      description = "USD the Agent's Runs may cost per UTC day. Crossing it stops the Run and pauses the Agent until the next UTC midnight, or until the Operator unpauses it. Null is no cap. The default of 10 is a starting guard against a looping Agent, not a measured figure: raise it for an Agent that does heavy work.";
    };
    runTimeout = lib.mkOption {
      type = lib.types.ints.positive;
      default = 7200;
      description = "Seconds a Run may last. When the time is up every process of the Run is killed and the Run is recorded as `timed_out`. The default of 7200 (two hours) is a starting figure: raise it for tickets that take longer, lower it to end a stuck Run sooner.";
    };
    maxConcurrentRuns = lib.mkOption {
      type = lib.types.nullOr lib.types.ints.positive;
      default = null;
      description = "Most Runs of this Agent at once, its Task Runs and Chat Runs together. Over it the Agent's Task Runs wait and start as its Runs end, while a chat message is refused (HTTP 429) meanwhile. Null, the default, is no cap of its own: only the global cap, `services.ferromancer.vm.maxConcurrentRuns`, holds.";
    };
    chat.enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Whether the Operator can chat with this Agent: only chatable Agents accept Conversations. Off by default, so an Agent works only from its Gitea work until you opt it in.";
    };
    subagent.enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Whether this Agent's Runs have the `subagent` tool, which starts child Pi processes on the Agent's model to work in parallel or in their own context. Their spend counts toward the Agent's `dailyCostCap`. Not recommended, and off by default: each child multiplies a Run's cost. Leave it off unless an Agent's work cannot be done without it.";
    };
    title = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "The Agent's job name, such as \"Lead planner\", shown under its name in the web interface and in the Config Mirror. It is display-only and grants nothing: it is not the Role and has no effect on permissions or on which Agent acts. Null, the default, shows the Role instead.";
    };
    reportsTo = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "The name of the Agent this one reports to, for display in the Config Mirror and the web interface. It grants nothing: it has no effect on permissions or on which Agent acts. It must name a declared Agent and must not form a cycle (an Agent cannot report to itself, directly or through others): the evaluation fails otherwise, so the web interface's tree always has a root. Null, the default, is no manager.";
    };
  };
}
