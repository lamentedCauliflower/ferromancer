# 119: Fewer NixOS evaluations in the flake checks

**What to build:** `nix flake check --no-build` takes 40 s, and the full `nix flake check` evaluates for 52 s before it builds anything. The eval-only checks pay most of it: `agent-assertions` alone takes 12 s, because each of its cases calls `failures`, which evaluates `(hostWith extra).config.assertions`, the assertions of a whole NixOS system with the Ferro guest inside, about eight times; `vm-options` (5 s) and `dev-vm-secret-paths` (6 s) do the same. Have these checks read only Ferromancer's own assertions, so each case does not force every NixOS module's, and bring the whole evaluation down to about half.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] Each case in `agent-assertions`, `vm-options` and `dev-vm-secret-paths` still fails on the same message for the same bad config, and the valid configs still pass; no case is dropped
- [x] The way the checks reach Ferromancer's assertions without forcing the rest of the system's is one shared helper in `flake.nix` (there are two `failures` definitions today, the host's and the dev host's); a real host still gets every assertion through the usual `config.assertions`
- [ ] Report `nix eval --raw .#checks.x86_64-linux.<name>.drvPath` times for those three checks, and `nix flake check --no-build`, before and after (baseline 12.0 s, 5.1 s, 5.9 s and 40 s); the target is at most 25 s for `--no-build` (reported below: 36.0 → 25.4 s, 0.4 s over the target)
- [ ] `nix flake check` passes

## Notes

- Per-check evaluation, 2026-11-22, each its own `nix eval` of `drvPath` (so each pays nixpkgs again): `agent-assertions` 12.0 s, `dev-vm-secret-paths` 5.9 s, `vm-options` 5.1 s, `runner`/`dev-vm`/`dev-vm-example` 5.0–5.1 s, `boot` 4.4 s, `secrets-share` 3.5 s, the rest 1–2 s.
- `runner`, `dev-vm` and `dev-vm-example` build a real guest, so they need a full evaluation; leave them be.
- If reading only Ferromancer's assertions turns out to need a new internal option on the host module, keep it internal (`visible = false`) and documented as existing for the checks.

### Implemented

- `nix/host.nix` now keeps its assertions in one `let` binding, `ferroAssertions`, assigned both to
  `config.assertions` (unchanged for a real host, enforced as before) and to a new internal option
  `services.ferromancer.assertions` (`internal = true`, `visible = false`, list of unspecified: the
  `{ assertion; message; }` entries as this module writes them, no other NixOS module's).
- `flake.nix` has one helper, `failuresOf hostFor extra`, that reads
  `(hostFor extra).config.services.ferromancer.assertions`; `failures = failuresOf hostWith` for the host checks
  and `failures = failuresOf devHost` in `dev-vm-secret-paths` (its own local `failures` used to be the second copy).
- Second saving found on the way: `e2e-host` used to evaluate `devHost { }` again (a whole dev host system, runner
  included) on top of `devVm`'s. It now shares a `devGuest` binding with `devVm`; `e2e-host`'s drvPath is unchanged.

### Measured (this machine, 16 cores, HEAD 6d34a45, second of two runs each)

| `nix eval --raw .#checks.x86_64-linux.<name>.drvPath` | before | after | ticket baseline |
| --- | --- | --- | --- |
| `agent-assertions` | 9.94 s | 1.82 s | 12.0 s |
| `vm-options` | 4.33 s | 1.62 s | 5.1 s |
| `dev-vm-secret-paths` | 4.98 s | 1.18 s | 5.9 s |
| `nix flake check --no-build` | 35.98 s | 25.42 s | 40 s |

- The assertion change alone took `--no-build` from 35.98 to 27.5 s; sharing the dev guest took it to 25.42 s
  (25.68 on the first run). That is 0.4 s over the 25 s target, and the rest is not eval-only: the 12 boot checks
  (a full node system each, 16.8 s in one process) and `runner`/`dev-vm`/`dev-vm-example` (a real guest each) now
  make up ~22 s of the 25.4 s. Reading only Ferromancer's assertions cut the eval-only checks' share from 13.5 s to
  about 4 s.

### Break tests (scratch worktree, config deliberately broken, then reverted)

- `inSecrets` → `true`: `dev-vm-secret-paths` fails with "a provider key that is a store path must be refused".
- `validName` → `true`: `agent-assertions` fails with "bad username: expected 'not a valid Gitea username' in:".
- the `vm.memory != 2048` assertion → `true`: `vm-options` fails with "2048 MiB must be refused with the qemu hang named:".
- A real host still enforces them through `config.assertions`: `nix eval` of a bad host's `system.build.toplevel.drvPath`
  fails with "Failed assertions: - services.ferromancer.vm.memory: qemu hangs …".
- `nix build --no-link` of `agent-assertions`, `vm-options`, `dev-vm-secret-paths`, `runner`, `dev-vm`, `pi-bundle`
  and `packages.{dev-vm,e2e-host}` all pass.
