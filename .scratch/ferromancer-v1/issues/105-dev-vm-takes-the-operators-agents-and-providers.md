# 105: Dev VM takes the Operator's Agents and providers

**What to build:** Ticket 102's `nix run .#dev-vm` boots a Ferro with no Agents and only an `anthropic` provider hard-coded in `nix/dev-vm-host.nix`. So it can't run what ticket 59 ran (four Agents on DeepSeek) or ticket 104's real-model probe without editing the repo. Let the Operator bring their own config: e.g. a flake function `lib.devVm { config = ./my-ferro.nix; }` (or `nix run .#dev-vm` reading a `ferro.nix` the Operator passes via `--override-input`), merged over the dev host module, with providers and Agents declared there and secret file names resolved inside `--secrets`. Found reviewing ticket 102.

**Blocked by:** 102 (Run the microVM without root)

**Status:** ready-for-agent

- [ ] An Operator declares Agents and providers (DeepSeek included) in their own Nix file, outside this repo, and boots them with the dev VM; the README shows how
- [ ] Secret file names in that config are relative to `--secrets` and never enter the store (an eval assertion refuses a store path or a literal secret)
- [ ] A check builds a dev VM from an example config with one DeepSeek Agent
