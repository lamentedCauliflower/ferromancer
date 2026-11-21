# 66: Ferro VM options: size, run cap and address

**What to build:** The spec's `vm` options exist and are used. The Operator can set vCPU and memory, which default to 4 and 8 GiB, and the global maximum of concurrent Runs, which defaults to 4. Today VM size is fixed at 2 vCPU and 2.5 GiB, and no ticket owned these options. The Ferro's `address` must be set explicitly, because a `localhost` default puts unusable clone URLs into Gitea. Found while reviewing ticket 03.

**Blocked by:** 03 (Boot a microVM with Postgres and Gitea)

**Status:** done

- [x] `vm.maxConcurrentRuns` exists with default 4 and sizes the Workspace pool (landed with ticket 13)
- [x] `vm.vcpu` and `vm.memory` exist with the spec defaults (4 and 8 GiB) and reach the microVM
- [x] Memory values that hit the known qemu hang at exactly 2 GiB are avoided or rejected with a message
- [x] `address` has no default, so building without it fails with a clear message
- [x] The runner check builds with non-default values

## Notes

- `services.ferromancer.vm.vcpu` (default 4) and `vm.memory` (MiB, default 8192) feed `microvm.vcpu` and `microvm.mem` of the guest directly (`nix/host.nix`), next to `vm.maxConcurrentRuns`.
- 2048 MiB: the locked microvm.nix (`194a254`, `lib/runners/qemu.nix`) only warns there — `lib.warnIf (mem == 2048 && machine == "microvm")`, pointing at microvm.nix#171 — so the host module asserts it away: `services.ferromancer.vm.memory: qemu hangs when the microVM has exactly 2048 MiB of RAM (microvm.nix#171); use 2047, 2049 or any other size.` Nothing in the repo sat on that size (the old fixed 2560 is now the 8192 default), so the assertion only guards the Operator.
- `address` is a required `str` again (its `localhost` default is gone, since a default would pin clone URLs only the host itself can use into Gitea). A host that leaves it out fails at eval: `The option 'services.ferromancer.address' was accessed but has no value defined. Try setting the option.` It is set wherever a host config lives in the repo: `localhost` in `flake.nix`'s test host, and `localhost` in `nix/dev-vm-host.nix` (whose only forward is `127.0.0.1:8080`, so that is the address an Operator's browser uses).
- Dev VM memory: left at the defaults, 4 vCPU and 8192 MiB. This host has 31 GiB, so 8 GiB leaves room for host-side Nix builds while running the Ferro, and it is far from the 2048 hang; an Operator who wants less can set `services.ferromancer.vm` in their own file (`lib.x86_64-linux.devVm`), any value but 2048.
- Checks: `runner` now builds the real runner from a host with non-default `vm.vcpu = 3; vm.memory = 3072` and asserts at eval that they reach the guest's `microvm` options; the built `bin/microvm-run` carries `-smp 3 -m 3072M`. The new `vm-options` eval check asserts the 4/8192 defaults, that `address` reaches Gitea's `ROOT_URL` (`http://localhost/gitea/`), that 2048 is refused with the qemu-hang message, that 2047 is accepted, and that a host without `address` does not evaluate.
- Unrelated, met while verifying: `gitea.com` answers 403 for `https://gitea.com/gitea/cli/archive/v2.0.0.tar.gz` from this network, so the pinned `gitea-cli` source could not be fetched. Its tree is unchanged (the API archive endpoint serves it), so it was fetched from `https://gitea.com/api/v1/repos/gitea/cli/archive/v2.0.0.tar.gz` and added to the store with `nix store add-path --name source`, whose unpacked hash equals the pinned one — no repo change.
