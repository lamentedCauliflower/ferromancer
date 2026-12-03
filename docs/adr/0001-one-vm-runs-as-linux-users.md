# One microVM per Ferro; Runs are Linux users, not VMs

Each Ferro is a single microVM (microvm.nix, qemu) declared on a NixOS host, and every Run executes as a fresh, throwaway Linux user inside it. Pi has no permission system, so the VM boundary is what protects the host; per-user separation only keeps Runs apart from each other. A VM per Run was rejected: microvm.nix has no dynamic spawn API, so it would need a custom spawner with unique networking, CIDs and sockets per instance, and it would cost boot time and RAM for every Run.

## Consequences

- The host must be NixOS; the microVM services exist only as a NixOS module.
- Runs share the guest kernel, Nix store overlay and Postgres. A malicious Run can affect its neighbours but not the host.
- `/tmp` and the root filesystem are tmpfs. Three disk volumes survive a VM reset: state, the Workspaces (each Run's Workspace is wiped when its Run ends) and the Nix store overlay.
- The VM boundary covers the host's network too, not only its files: the VM's user-mode NIC opens a Run's connections from the host itself, so a Run could reach the host's LAN address and every machine on its private networks. The guest's firewall drops, by the pool users' uid and the Nix build users' gid, everything in a private, link-local or CGNAT range (and the gateway and the guest's own addresses), apart from the resolver's port 53 and the addresses the Operator names in `services.ferromancer.runAllowedAddresses`. Runs reach the internet and Gitea, and the Operator's LAN only by that opt-in. Not covered: the host's public addresses (a global IPv6 address, or the public IPv4 of a host with no NAT). qemu connects to one from the host itself, so a service the host binds on every address answers a Run there even when the host's firewall keeps it from the internet; closing that needs a rule on the host, by the uid qemu runs as, not in the guest.
