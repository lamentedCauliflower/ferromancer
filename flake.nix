{
  description = "Ferromancer: a focused code factory in a NixOS microVM";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    microvm = {
      url = "github:microvm-nix/microvm.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, microvm }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      host = nixpkgs.lib.nixosSystem {
        inherit system;
        modules = [
          self.nixosModules.default
          {
            services.ferromancer = {
              enable = true;
              operator = { username = "op"; email = "op@example.com"; passwordFile = "/run/secrets/op"; };
              providers.anthropic.apiKeyFile = "/run/secrets/anthropic";
            };
            boot.loader.grub.enable = false;
            fileSystems."/" = { device = "none"; fsType = "tmpfs"; };
            system.stateVersion = "26.05";
          }
        ];
      };
    in
    {
      # Import on the host and set `services.ferromancer.enable = true`.
      nixosModules.default = import ./nix/host.nix { inherit self microvm; };
      # What runs inside the Ferro VM; also the node under test.
      nixosModules.guest = ./nix/guest.nix;

      packages.${system}.default = pkgs.callPackage ./nix/package.nix { };

      checks.${system} = {
        boot = import ./nix/boot-test.nix { inherit self pkgs; };
        # Builds the real microVM runner from a host config with the required options only.
        runner = host.config.microvm.vms.ferro.config.config.microvm.declaredRunner;
        # Secrets reach the guest through a read-only share and systemd credentials, never the store.
        secrets-share =
          let
            guest = host.config.microvm.vms.ferro.config.config;
            creds = guest.systemd.services.ferromancer.serviceConfig.LoadCredential
              ++ [ guest.systemd.services.ferromancer-bootstrap.serviceConfig.LoadCredential ];
          in
          assert builtins.any (sh: sh.tag == "secrets" && sh.proto == "virtiofs" && sh.readOnly
            && sh.source == "/run/secrets" && sh.mountPoint == "/run/host-secrets") guest.microvm.shares;
          assert creds == [ "provider-anthropic:/run/host-secrets/anthropic" "operator-password:/run/host-secrets/op" ];
          pkgs.runCommand "secrets-share" { } "touch $out";
      };
    };
}
