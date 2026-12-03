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
