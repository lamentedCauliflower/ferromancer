{ self, microvm }:
{ config, lib, ... }:
{
  imports = [ microvm.nixosModules.host ];

  options.services.ferromancer.enable = lib.mkEnableOption "a Ferromancer microVM (Gitea + Postgres)";

  config = lib.mkIf config.services.ferromancer.enable {
    microvm.vms.ferro.config = {
      imports = [ self.nixosModules.guest ];
      microvm = {
        hypervisor = "qemu";
        vcpu = 2;
        mem = 2560; # not 2048: qemu hangs at exactly 2GB (microvm.nix#171)
        # Only this volume survives a VM restart; the rest of the guest is tmpfs.
        volumes = [{
          image = "state.img";
          mountPoint = "/state";
          size = 10240; # MiB, sparse
        }];
      };
    };
  };
}
