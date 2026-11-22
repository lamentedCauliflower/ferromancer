# 119: Fewer NixOS evaluations in the flake checks

**What to build:** `nix flake check --no-build` takes 40 s, and the full `nix flake check` evaluates for 52 s before it builds anything. The eval-only checks pay most of it: `agent-assertions` alone takes 12 s, because each of its cases calls `failures`, which evaluates `(hostWith extra).config.assertions`, the assertions of a whole NixOS system with the Ferro guest inside, about eight times; `vm-options` (5 s) and `dev-vm-secret-paths` (6 s) do the same. Have these checks read only Ferromancer's own assertions, so each case does not force every NixOS module's, and bring the whole evaluation down to about half.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] Each case in `agent-assertions`, `vm-options` and `dev-vm-secret-paths` still fails on the same message for the same bad config, and the valid configs still pass; no case is dropped
- [ ] The way the checks reach Ferromancer's assertions without forcing the rest of the system's is one shared helper in `flake.nix` (there are two `failures` definitions today, the host's and the dev host's); a real host still gets every assertion through the usual `config.assertions`
- [ ] Report `nix eval --raw .#checks.x86_64-linux.<name>.drvPath` times for those three checks, and `nix flake check --no-build`, before and after (baseline 12.0 s, 5.1 s, 5.9 s and 40 s); the target is at most 25 s for `--no-build`
- [ ] `nix flake check` passes

## Notes

- Per-check evaluation, 2026-11-22, each its own `nix eval` of `drvPath` (so each pays nixpkgs again): `agent-assertions` 12.0 s, `dev-vm-secret-paths` 5.9 s, `vm-options` 5.1 s, `runner`/`dev-vm`/`dev-vm-example` 5.0–5.1 s, `boot` 4.4 s, `secrets-share` 3.5 s, the rest 1–2 s.
- `runner`, `dev-vm` and `dev-vm-example` build a real guest, so they need a full evaluation; leave them be.
- If reading only Ferromancer's assertions turns out to need a new internal option on the host module, keep it internal (`visible = false`) and documented as existing for the checks.
