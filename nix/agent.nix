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
