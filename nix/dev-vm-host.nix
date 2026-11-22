# The host config behind `nix run .#dev-vm` (ticket 102): a real Ferro an ordinary user with `/dev/kvm` can boot. Its port needs no
# root and is forwarded on this machine's loopback only; the secret files are named here, never read, and the app hands their
# directory to virtiofsd at run time, so the store holds no secret and no real secrets path.
{ lib, ... }:
{
  services.ferromancer = {
    enable = true;
    address = "localhost"; # the Operator's own machine: the forward below is on its loopback
    port = 8080; # 80 needs root
    secretsDir = "/secrets"; # a placeholder: only the file names below reach the guest, as /run/host-secrets/*
    operator = { username = "op"; email = "op@example.com"; passwordFile = "/secrets/op"; };
    providers.anthropic.apiKeyFile = "/secrets/anthropic"; # optional: a missing file only leaves its Agents unhealthy
  };
  microvm.vms.ferro.config = {
    # A store disk that builds fast: plain lz4 takes 7 s where microvm.nix's default flags take 34 s, for a 17 % bigger image
    # (ticket 112). This is the development VM, so a change and `nix run .#dev-vm` come back sooner.
    microvm.storeDiskErofsFlags = [ "-zlz4" ];
    # The host module forwards on every address; a dev Ferro is reached from this machine only.
    microvm.forwardPorts = lib.mkForce [{ host = { address = "127.0.0.1"; port = 8080; }; guest.port = 80; }];
    # The guest has no sshd and no root password: the app's terminal is the serial console, and it logs in as root (`findmnt`, `journalctl`).
    services.getty.autologinUser = "root";
  };
  boot.loader.grub.enable = false;
  fileSystems."/" = { device = "none"; fsType = "tmpfs"; };
  system.stateVersion = "26.05";
}
