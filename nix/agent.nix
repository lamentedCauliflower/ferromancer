# The shape of one `agents.<name>`; shared by the host and guest modules.
# Limits and the like are added by the tickets that use them.
{ lib }:
let
  opt = type: lib.mkOption { inherit type; };
  str = lib.types.str;
  # A source is one tagged attribute, e.g. `{ npm = { name = ...; version = ...; hash = ...; }; }`.
  tag = lib.types.attrTag;
in
lib.types.submodule {
  options = {
    role = lib.mkOption {
      type = lib.types.enum [ "owner" "planner" "implementer" "reviewer" ];
      description = "Permission level, enforced by Gitea.";
    };
    description = lib.mkOption { type = lib.types.str; description = "One line on what this Agent is for."; };
    model = lib.mkOption {
      type = lib.types.str;
      example = "anthropic/claude-sonnet-5-5";
      description = "`<provider>/<model id>`; the provider must be declared in `providers`.";
    };
    thinking = lib.mkOption {
      type = lib.types.nullOr (lib.types.enum [ "off" "minimal" "low" "medium" "high" "xhigh" "max" ]);
      default = null;
      description = "Pi's thinking level; null leaves Pi's default (medium). Only models that support thinking honour it.";
    };
    prompt = lib.mkOption {
      type = lib.types.lines;
      default = "";
      description = "The Agent's own system prompt, appended after the Ferro base and its Role's default.";
    };
    tools.exclude = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      example = [ "bash" ];
      description = "Exact names of Pi tools to remove from the default selection (read, bash, edit, write).";
    };
    skills = lib.mkOption {
      type = lib.types.listOf (tag {
        github = opt (lib.types.submodule { options = {
          owner = opt str; repo = opt str; rev = opt str; hash = opt str;
          path = lib.mkOption { type = str; default = ""; description = "The skill's directory in the repository; empty is its root."; };
        }; });
        builtin = lib.mkOption { type = str; description = "The name of a skill directory in `nix/skills`."; };
        inline = opt (lib.types.submodule { options = { name = opt str; text = opt lib.types.lines; }; });
      });
      default = [ ];
      example = [ { builtin = "ferro-placeholder"; } { inline = { name = "hi"; text = "---\nname: hi\ndescription: Say hi\n---\nSay hi."; }; } ];
      description = "Skills the Agent's Runs can load, besides its Role's default skills (owner: grill-with-docs, to-spec, domain-modeling; planner: to-tickets; implementer: implement, tdd). `inline.text` is a whole SKILL.md, frontmatter included. Fetched at build time with the given hash; a wrong one fails the build.";
    };
    extensions = lib.mkOption {
      type = lib.types.listOf (tag {
        npm = opt (lib.types.submodule { options = { name = opt str; version = opt str; hash = opt str; }; });
        git = opt (lib.types.submodule { options = { url = opt str; rev = opt str; hash = opt str; }; });
      });
      default = [ ];
      description = "Pi packages loaded into every Run, fetched at build time with the given hash (a wrong one fails the build). Runtime `dependencies` are not supported: the build refuses a package that declares any.";
    };
    defaultExtensions.exclude = lib.mkOption {
      type = lib.types.listOf (lib.types.enum [ "mcp" "todo" "web-search" "web-fetch" "subagent" ]);
      default = [ ];
      example = [ "web-search" ];
      description = ''
        Default extensions to leave out of this Agent's bundle (ticket 18); every Agent has the rest, in Task and Chat Runs.
        `mcp` is Pi's built-in MCP client, `todo` the `todo` tool, `web-search` the Brave `web_search` tool (usable only when
        `services.ferromancer.webSearch.apiKeyFile` is set), `web-fetch` the `web_fetch` tool and `subagent` the `subagent` tool.
        More extensions go in `extensions`.
      '';
    };
    mcpServers = lib.mkOption {
      type = lib.types.attrsOf (lib.types.attrsOf lib.types.anything);
      default = { };
      example = lib.literalExpression ''{ files = { command = "''${pkgs.mcp-server-filesystem}/bin/mcp-server-filesystem"; args = [ "/workspace" ]; }; docs.url = "https://example.com/mcp"; }'';
      description = ''
        MCP servers for Pi's built-in MCP client, written as the bundle's `mcp.json` (the `mcpServers` entries of Pi's docs/mcp.md:
        `command` and `args` for a stdio server, `url` for an HTTP one, plus `env`, `headers`, `timeout`, `exposure`, `description`). With none, MCP is
        present but idle. A stdio server's command must already exist in the guest or the store (nothing is installed at Run time), and it
        runs as the Run's pool user inside the Run's network namespace, like `bash`. `${"$"}{VAR}` in `env` and `headers` reads the Run's
        environment, which holds only the provider key (`FERRO_API_KEY`) and the Brave key. These values land in the Nix store, so never write a secret into them.
        Ignored when `mcp` is in `defaultExtensions.exclude`.
      '';
    };
    dailyCostCap = lib.mkOption {
      type = lib.types.nullOr lib.types.number;
      default = 10;
      description = "USD the Agent's Runs may cost per UTC day. Crossing it stops the Run and pauses the Agent until the next UTC midnight (or the Operator unpauses it); null is no cap.";
    };
    runTimeout = lib.mkOption {
      type = lib.types.ints.positive;
      default = 7200;
      description = "Seconds a Run may last, from the start of its unit. systemd then kills every process of the Run (ferro-run sets RuntimeMaxSec) and it is recorded as timed_out.";
    };
    maxConcurrentRuns = lib.mkOption {
      type = lib.types.nullOr lib.types.ints.positive;
      default = null;
      description = "Most Runs of this Agent at once, its Task Runs and Chat Runs together (an Agent over it waits: its items start as Runs end, and a chat message is refused with 503 meanwhile). Null is no cap of its own: only the global cap (`vm.maxConcurrentRuns`) holds.";
    };
    chat.enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Whether the Operator can chat with this Agent: only chatable Agents accept Conversations.";
    };
    reportsTo = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Display-only hierarchy; another Agent's name. Has no effect on permissions.";
    };
  };
}
