# Ferromancer

A focused code factory: Agents defined in Nix run the Pi harness inside a microVM and coordinate solely through a private Gitea
instance. The vocabulary is in [GLOSSARY.md](GLOSSARY.md).

## Docs

- Installing a Ferro on a NixOS host: [docs/install.md](docs/install.md) (flake inputs, required options, secrets with sops-nix, sizing, and the check that ends each step).
- Trying a Ferro on your own machine, without root: [docs/dev-vm.md](docs/dev-vm.md) (boot the dev VM, check it end to end, bring your own Agents and providers).
- Declaring an Agent: [docs/agents.md](docs/agents.md) (what each Role can do in Gitea, how prompts layer, skills, extensions, providers and custom endpoints, limits, and what every Agent can read of the others).
- Looking up an option of `services.ferromancer`: [docs/options.md](docs/options.md) (every option with its type, default and effect).
- Contributing to Ferromancer's code: [docs/testing.md](docs/testing.md) (the testing tiers, cheapest first).
