# 105: Dev VM takes the Operator's Agents and providers

**What to build:** Ticket 102's `nix run .#dev-vm` boots a Ferro with no Agents and only an `anthropic` provider hard-coded in `nix/dev-vm-host.nix`. So it can't run what ticket 59 ran (four Agents on DeepSeek) or ticket 104's real-model probe without editing the repo. Let the Operator bring their own config: e.g. a flake function `lib.devVm { config = ./my-ferro.nix; }` (or `nix run .#dev-vm` reading a `ferro.nix` the Operator passes via `--override-input`), merged over the dev host module, with providers and Agents declared there and secret file names resolved inside `--secrets`. Found reviewing ticket 102.

**Blocked by:** 102 (Run the microVM without root)

**Status:** done

- [x] An Operator declares Agents and providers (DeepSeek included) in their own Nix file, outside this repo, and boots them with the dev VM; the README shows how
- [x] Secret file names in that config are relative to `--secrets` and never enter the store (an eval assertion refuses a store path or a literal secret)
- [x] A check builds a dev VM from an example config with one DeepSeek Agent

## Notes

- `ferromancer.lib.x86_64-linux.devVm ./my-ferro.nix` (`flake.nix`'s `lib.${system}.devVm = devVmFor`) returns the same `packages.dev-vm` app, with the Operator's file merged over `nix/dev-vm-host.nix` (`devHost extra`); `packages`/`apps.dev-vm` is `devVmFor { }` and still boots the dev Ferro with no Agents. The README shows the one-liner `nix run --impure --expr '{ default = (builtins.getFlake "/path/to/ferromancer").lib.x86_64-linux.devVm ./my-ferro.nix; }' default -- --dir ... --secrets ...` (the `default` attribute path is what `nix run --expr` needs) and the same as an output of the Operator's own flake. An Operator's file is a plain host-module module, so it also takes `agents.<name>.dailyCostCap`, `thinking`, prompts, skills and so on.
- Secret file names are written under the dev host's `secretsDir` placeholder `/secrets` (`providers.deepseek.apiKeyFile = "/secrets/deepseek"` is the file `deepseek` in the `--secrets` directory); the host module already maps that prefix into the guest's `/run/host-secrets` and copies nothing else, and only the name ever reaches the store. A store path (`"${./my-ferro.nix}"`) or a bare name (`"brave"`) fails `dev-vm-secret-paths` with the host module's "must be inside services.ferromancer.secretsDir" assertion.
- Checks: `dev-vm-example` is `devVmFor ./nix/dev-vm-example.nix`, and through its references the guest closure with one Agent's bundle; `dev-vm-secret-paths` asserts the example is valid and that a store path and a bare file name are refused at eval. `nix/dev-vm-example.nix` is the one DeepSeek Agent (`deepseek/deepseek-flash`, thinking `low`, `dailyCostCap = 1`, ticket 59's choices).
- Smoke boot, 2026-11-21, unprivileged with `/dev/kvm`, from the example config (the `nix run --impure --expr` one-liner) against a `mktemp -d` secrets dir (0700) holding `op` and the key `install -m 0400 .secrets/deepseek`; no Run started. Gitea `200` at `/gitea/`, `/api/agents` `401` unauthenticated, the Operator's sign-in (the OAuth flow of ticket 59's notes, replayed with curl) `303` back to `/`, and `/api/agents` then showed `dev` with `"healthy":true` (provisioned, its key found). Ctrl-C left no qemu or virtiofsd behind; the temp dir was removed.
- Not exercised: an actual Run on the configured Agent (ticket 104's probe), and a provider with an endpoint of its own (`baseUrl`/`api`) declared from an Operator's file — the example uses Pi's built-in `deepseek`.
