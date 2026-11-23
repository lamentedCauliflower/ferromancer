# 06: Install guide

**What to build:** An external agent can install a Ferro on a real NixOS host from one guide, from adding the flake input to the Operator signing in. Each step ends on a state the agent can check. Every Nix snippet is a real file that a flake check evaluates, so copying one works. The README map gains the install line. See the spec's "External docs" decisions and the "installing a Ferro" stories.

**Blocked by:** 01 (Options reference generated and kept current), 02 (README becomes a map)

**Status:** ready-for-agent

- [ ] States the host requirements: NixOS and KVM.
- [ ] Shows the flake inputs to add and importing the host module, and links the options reference for every option rather than restating it.
- [ ] Explains the required options (`address`, the Operator account) and why `address` matters: it is in Gitea's root URL and every clone URL.
- [ ] Explains the secrets layout: every secret file under `secretsDir`, a missing one allowed, a store path refused. Gives a worked sops-nix example for the Operator password and one provider key.
- [ ] Gives sizing guidance: vCPU, memory and the 2048 MiB hang, the three volumes and what fills each. States that a Ferro with zero Agents is valid.
- [ ] Each step ends on a checkable criterion: the host config evaluates; the rebuild succeeds; Gitea answers at `/gitea/` on the address and port; the Operator signs in.
- [ ] The example host config and the sops-nix example are files evaluated by the existing assertion check with no failing assertion.
- [ ] The README map gains one line for installing on a NixOS host.
