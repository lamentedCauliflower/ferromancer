# One microVM per Ferro; Runs are Linux users, not VMs

Each Ferro is a single microVM (microvm.nix, qemu) declared on a NixOS host, and every Run executes as a fresh, throwaway Linux user inside it. Pi has no permission system, so the VM boundary is what protects the host; per-user separation only keeps Runs apart from each other. A VM per Run was rejected: microvm.nix has no dynamic spawn API, so it would need a custom spawner with unique networking, CIDs and sockets per instance, and it would cost boot time and RAM for every Run.

## Consequences

- The host must be NixOS; the microVM services exist only as a NixOS module.
- Runs share the guest kernel, Nix store overlay and Postgres. A malicious Run can affect its neighbours but not the host.
- `/tmp` and the root filesystem are tmpfs. Three disk volumes survive a VM reset: state, the Workspaces (each Run's Workspace is wiped when its Run ends) and the Nix store overlay.
