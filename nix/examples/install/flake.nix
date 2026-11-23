{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    ferromancer = {
      url = "git+https://gitea.luna.monkeymeat.xyz/isaac/ferromancer";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    sops-nix = {
      url = "github:Mic92/sops-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, ferromancer, sops-nix, ... }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./configuration.nix # the host's existing configuration
        ferromancer.nixosModules.default # imports microvm.nix's host module itself
        sops-nix.nixosModules.sops
        ./ferro.nix
      ];
    };
  };
}
