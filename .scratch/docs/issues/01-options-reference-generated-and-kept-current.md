# 01: Options reference generated and kept current

**What to build:** An external agent writing an Operator's NixOS config can read every `services.ferromancer.*` option (type, default, description) in a committed Markdown reference, without running Nix. The reference is generated from the host module, so it never drifts, and a flake check fails whenever an option changes without the reference being regenerated. Every option description reads well to an outside reader. See the spec's "External docs" decisions.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The reference is generated with `nixosOptionsDoc` from the host module and covers only `services.ferromancer.*`, not the guest's internal `ferromancer.*` options.
- [ ] The reference is committed in the docs folder, and a flake output or app regenerates it in one command.
- [ ] A new flake check fails when the committed reference differs from a fresh generation, and its failure message names the regenerate command.
- [ ] Shown: change one option description, see the check go red; regenerate, see it go green.
- [ ] Every description states its effect, its unit (where it has one) and why its default is what it is. None uses source-relative wording ("below", "above") or ticket numbers. `vm.memory`'s "asserted below" is the known case.
- [ ] Defaults that are Nix expressions render readably in the reference (e.g. `defaultText` where a raw default would print a store path or a long expression).
