# 06: Install guide

**What to build:** An external agent can install a Ferro on a real NixOS host from one guide, from adding the flake input to the Operator signing in. Each step ends on a state the agent can check. Every Nix snippet is a real file that a flake check evaluates, so copying one works. The README map gains the install line. See the spec's "External docs" decisions and the "installing a Ferro" stories.

**Blocked by:** 01 (Options reference generated and kept current), 02 (README becomes a map)

**Status:** done

- [x] States the host requirements: NixOS and KVM.
- [x] Shows the flake inputs to add and importing the host module, and links the options reference for every option rather than restating it.
- [x] Explains the required options (`address`, the Operator account) and why `address` matters: it is in Gitea's root URL and every clone URL.
- [x] Explains the secrets layout: every secret file under `secretsDir`, a missing one allowed, a store path refused. Gives a worked sops-nix example for the Operator password and one provider key.
- [x] Gives sizing guidance: vCPU, memory and the 2048 MiB hang, the three volumes and what fills each. States that a Ferro with zero Agents is valid.
- [x] Each step ends on a checkable criterion: the host config evaluates; the rebuild succeeds; Gitea answers at `/gitea/` on the address and port; the Operator signs in.
- [x] The example host config and the sops-nix example are files evaluated by the existing assertion check with no failing assertion.
- [x] The README map gains one line for installing on a NixOS host.

## Notes

- Snippets: `nix/examples/install/{flake,ferro,configuration}.nix`. `flake.nix` and `ferro.nix` are quoted verbatim in `docs/install.md`; `configuration.nix` is a stand-in for the host's own configuration, so the example evaluates alone. The `assertions` check in `flake.nix` imports the example flake's `outputs` (with this flake as `ferromancer`), takes `nixosConfigurations.myhost`, and requires no failing assertion in `config.assertions` (every module's), the Ferro enabled, and that `docs/install.md` contains each snippet file verbatim (a drifted copy fails the check; confirmed by editing the page).
- sops choice: the example uses real sops-nix option names, and the check evaluates it with a small stub module for `sops.defaultSopsFile`, `sops.age.keyFile` and `sops.secrets.<name>.{path,mode,owner,sopsFile}` (defaults copied from sops-nix `modules/sops/default.nix`, rev 7c637af). Ferromancer's flake gains no sops-nix input. Chosen over a plain-files variant because the guide's worked example is then the evaluated file.
- Beyond the stub: I also evaluated a scratch copy of the example flake (real sops-nix input, `follows`, local Ferromancer) with `nix eval --raw .#nixosConfigurations.myhost.config.system.build.toplevel.drvPath`. It printed a `.drv`. It failed first on sops-nix's own "No key source configured" assertion, so `ferro.nix` sets `sops.age.keyFile`. Setting `vm.memory = 2048` there printed the qemu-hang message.
- Facts from code: `address`/`port` in `rootUrl`; the host module imports `microvm.nixosModules.host` itself, so the host flake needs no microvm input; `port` is forwarded on all host addresses and the host module opens no firewall port; the secrets copy service skips a missing file; VM volumes live in microvm.nix's default `/var/lib/microvms/ferro/`; `/` redirects (303) to `/auth/login` and `/gitea/api/v1/version` answers an authenticated request (`nix/e2e-host.sh`); Gitea has `REQUIRE_SIGNIN_VIEW`, and only Gitea administrators sign in to the UI (`src/auth.rs`).
- Not verified: a real `nixos-rebuild switch` on a host, the VM starting on switch (read from microvm.nix's `microvms.target`, not run), `journalctl -u microvm@ferro -u ferromancer-secrets` showing a missing secret (the copy script prints it to stderr), the HTTP status that `/gitea/` gives an unauthenticated `curl` (the guide accepts any status), the `git+https://gitea.luna.monkeymeat.xyz/...` URL (taken from `docs/dev-vm.md`, not fetched). The Agents guide (ticket 07) is named, not linked, until it exists.
- Checks: `nix build .#checks.x86_64-linux.assertions`: red before the snippet files existed (missing `nix/examples/install/flake.nix`), then green; green again with `--rebuild`. `nix build .#checks.x86_64-linux.options-doc`: pass. `nix run .#options-doc`: `docs/options.md` unchanged. No VM check run (the module is unchanged).
