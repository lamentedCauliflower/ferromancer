{ config, ... }:
{
  # sops-nix decrypts these at boot into /run/secrets, which is the default `services.ferromancer.secretsDir`.
  # `.path` is a string, so neither a secret nor its place in the store ever exists. The defaults (owner root,
  # mode 0400) suit the Ferro: the module copies each file as root.
  sops.age.keyFile = "/var/lib/sops-nix/key.txt"; # the host's age key; sops-nix asserts that some key source exists
  sops.defaultSopsFile = ./secrets.yaml; # made with `sops secrets.yaml`, holding the two keys below
  sops.secrets.ferro-operator-password = { };
  sops.secrets.ferro-anthropic-key = { };

  services.ferromancer = {
    enable = true;
    address = "ferro.example.com"; # the name the Operator and the Agents use; it is in every clone URL
    operator = {
      username = "alice"; # not `ferro`, the org's name
      email = "alice@example.com";
      passwordFile = config.sops.secrets.ferro-operator-password.path;
    };
    providers.anthropic.apiKeyFile = config.sops.secrets.ferro-anthropic-key.path;

    # Sizing: raise the first four together. Sizes are GiB on sparse volumes, fixed when the image is created.
    vm = {
      vcpu = 8;
      memory = 16384; # MiB; exactly 2048 hangs qemu and is refused
      maxConcurrentRuns = 6;
      workspacesSize = 100;
    };
  };
}
