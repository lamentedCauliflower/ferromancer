# A stand-in for the host's own configuration (hardware, boot loader, users, ...), so that this directory evaluates on its own.
{
  boot.loader.grub.enable = false;
  fileSystems."/" = { device = "none"; fsType = "tmpfs"; };
  system.stateVersion = "26.05";
}
