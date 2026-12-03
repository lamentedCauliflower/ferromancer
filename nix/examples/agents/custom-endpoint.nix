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
