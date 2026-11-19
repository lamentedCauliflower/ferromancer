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
    in
    {
      # Import on the host and set `services.ferromancer.enable = true`.
      nixosModules.default = import ./nix/host.nix { inherit self microvm; };
      # What runs inside the Ferro VM; also the node under test.
      nixosModules.guest = ./nix/guest.nix;

      packages.${system}.default = pkgs.callPackage ./nix/package.nix { };

      checks.${system} = {
        boot = import ./nix/boot-test.nix { inherit self pkgs; };
        # Builds the real microVM runner from a host config with only `enable = true`.
        runner =
          (nixpkgs.lib.nixosSystem {
            inherit system;
            modules = [
              self.nixosModules.default
              {
                services.ferromancer = {
                  enable = true;
                  operator = { username = "op"; email = "op@example.com"; passwordFile = "/run/secrets/op"; };
                };
                boot.loader.grub.enable = false;
                fileSystems."/" = { device = "none"; fsType = "tmpfs"; };
                system.stateVersion = "26.05";
              }
            ];
          }).config.microvm.vms.ferro.config.config.microvm.declaredRunner;
      };
    };
}
