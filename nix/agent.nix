# The shape of one `agents.<name>`; shared by the host and guest modules.
# Skills, extensions, limits and the like are added by the tickets that use them.
{ lib }:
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
    dailyCostCap = lib.mkOption {
      type = lib.types.nullOr lib.types.number;
      default = 10;
      description = "USD the Agent's Runs may cost per UTC day. Crossing it stops the Run and pauses the Agent until the next UTC midnight (or the Operator unpauses it); null is no cap.";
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
