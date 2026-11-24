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
      subagent.enable = true; # research fans out to child Pi processes; their spend counts toward the cap

      # A server that needs no key of its own: a Run holds only the provider key and the search key.
      mcpServers.docs = {
        url = "https://docs.example.com/mcp";
        description = "The product documentation.";
      };
    };
  };
}
