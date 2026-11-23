# 01: Options reference generated and kept current

**What to build:** An external agent writing an Operator's NixOS config can read every `services.ferromancer.*` option (type, default, description) in a committed Markdown reference, without running Nix. The reference is generated from the host module, so it never drifts, and a flake check fails whenever an option changes without the reference being regenerated. Every option description reads well to an outside reader. See the spec's "External docs" decisions.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] The reference is generated with `nixosOptionsDoc` from the host module and covers only `services.ferromancer.*`, not the guest's internal `ferromancer.*` options.
- [x] The reference is committed in the docs folder, and a flake output or app regenerates it in one command.
- [x] A new flake check fails when the committed reference differs from a fresh generation, and its failure message names the regenerate command.
- [x] Shown: change one option description, see the check go red; regenerate, see it go green.
- [x] Every description states its effect, its unit (where it has one) and why its default is what it is. None uses source-relative wording ("below", "above") or ticket numbers. `vm.memory`'s "asserted below" is the known case.
- [x] Defaults that are Nix expressions render readably in the reference (e.g. `defaultText` where a raw default would print a store path or a long expression).

## Notes

- `flake.nix`: `optionsDoc` is `pkgs.nixosOptionsDoc` over `host.options.services.ferromancer` only (the guest's `ferromancer.*` lives inside `microvm.vms.ferro.config`, so it never enters). `transformOptions` drops declarations, which would print store paths. `nix run .#options-doc` (run from the repo root) writes `docs/options.md`. The `options-doc` check diffs the committed file against a fresh one and fails with "run `nix run .#options-doc` and commit it".
- `nixosOptionsDoc` keeps `warningsAreErrors`: it fails the build for any option without a description. That surfaced 16 undocumented `skills.*` and `extensions.*` sub-options in `nix/agent.nix` (`opt` now takes a description), so the reference now covers them. This replaces a description lint for free.
- No default needed a `defaultText`: none renders a store path or a long expression (`15 * 60` evaluates to 900). The `mcpServers` example already uses `literalExpression`.
- Description pass over every `services.ferromancer.*` option in `nix/host.nix` and `nix/agent.nix`: effect, unit, why the default. Removed "below"/"above" (`vm.memory`, `secretsDir`) and ticket numbers (also from the hidden internal `assertions` option). I wrote the default rationales (e.g. 4 Runs for 4 vCPU, 40 GiB for 4 Workspaces) from the module's own numbers; the Operator may want to correct any that is not the real reason. I checked claims against the source (description and prompt are in the Config Mirror; `mcpServers` is not, so its description does not say so).
- Not covered here (later tickets): the `ferro-placeholder` example and Role default skill list in the `skills` description will change when the `ferro` skill lands.
- Shown red then green: edited the `org` description, `options-doc` failed with the diff and the regenerate command; `nix run .#options-doc`, then green; reverted and regenerated, green.
- Checks run, all pass: `options-doc`, `assertions`, `agent-assertions`, `vm-options`, `pi-bundle`, `dev-vm-secret-paths` (`nix build .#checks.x86_64-linux.<name>`). The full `nix flake check` was left to the reviewer.
