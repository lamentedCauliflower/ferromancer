# The shape of one `agents.<name>`; shared by the host and guest modules.
# Prompt, skills, extensions, limits and the like are added by the tickets that use them.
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
    reportsTo = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "Display-only hierarchy; another Agent's name. Has no effect on permissions.";
    };
  };
}
