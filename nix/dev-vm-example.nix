# An example Operator config for the dev VM (ticket 105): one Agent on DeepSeek. Copy it outside the repo, add your Agents and
# providers, and boot it with `lib.x86_64-linux.devVm ./my-ferro.nix` (docs/dev-vm.md). A secret file name is a name under the dev host's
# `/secrets` placeholder: `/secrets/deepseek` is the file `deepseek` in the directory given to `--secrets`. Anything else (a store
# path, a literal key) fails the eval: the host module asserts it, so no secret and no store path ever reaches the store.
{ ... }:
{
  services.ferromancer = {
    providers.deepseek.apiKeyFile = "/secrets/deepseek";
    agents.dev = {
      role = "implementer";
      description = "Implements tickets on DeepSeek.";
      model = "deepseek/deepseek-flash"; # ticket 59's choice
      thinking = "low";
      dailyCostCap = 1;
    };
  };
}
