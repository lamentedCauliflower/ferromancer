# Install a Ferro on a NixOS host

A Ferro is one microVM on a NixOS host, declared by the `services.ferromancer` options of this flake's NixOS module. This guide takes a host
flake from "no Ferro" to "the Operator signs in". Each step ends on a state you can check; move on when it holds.

[docs/options.md](options.md) lists every option with its type, default and effect. This guide names an option only for the reason it
matters; look the value up there. The vocabulary (Ferro, Operator, Agent) is in [GLOSSARY.md](../GLOSSARY.md). Writing Agents is the
[Agents guide](agents.md)'s job; a Ferro with zero Agents is valid and runs Gitea and the web interface alone, which is the right first install. To try a Ferro without a NixOS host or root, use the [dev VM](dev-vm.md); it runs the same
module.

## 1. Check the host

- NixOS on x86_64-linux (the flake exports that system only), managed by a flake.
- `/dev/kvm` exists: `ls -l /dev/kvm`. microvm.nix runs qemu as the `microvm` user in group `kvm`. On a cloud host, enable nested
  virtualisation; in firmware, enable VT-x or AMD-V.
- Free host disk for the three sparse volumes of step 4, under `/var/lib/microvms/ferro/`.

Done when `/dev/kvm` is listed.

## 2. Add the flake inputs

Ferromancer's module imports microvm.nix's host module itself, and Ferromancer's flake locks microvm.nix, so the host flake adds no
microvm.nix input. The `follows` lines keep one nixpkgs in the lock. The sops-nix input serves step 3.

**Your nixpkgs decides the versions in the VM.** The VM is built from the host's `pkgs`, so the host's nixpkgs decides the Pi, Gitea and
Podman versions in it, and whether Ferromancer's patches to Gitea and Podman still apply and its pin on Pi (`PI_VERSION` in
[src/pi.rs](../src/pi.rs)) still holds. Ferromancer's own checks run against the nixpkgs in its `flake.lock`. To run exactly that, make the
host follow it: in the flake below, replace the host's `nixpkgs.url` line with `nixpkgs.follows = "ferromancer/nixpkgs";` and delete
`inputs.nixpkgs.follows = "nixpkgs";` from the `ferromancer` input. The whole host then runs that nixpkgs revision, which is
`nixos-unstable` as of the lock, not only the Ferro; evaluating the example that way gives a `.drv` of the locked revision. Keep your own
nixpkgs when the host must stay on its release, and expect a rebuild to fail on a patch that no longer applies. Deleting only the
`ferromancer` input's `follows` line does not pin the VM: it pins Ferromancer's backend package, and the VM still takes the host's nixpkgs.

The snippets of this guide are the files of [nix/examples/install](../nix/examples/install): `flake.nix`, `ferro.nix` and a stand-in
`configuration.nix` for your host's own. A flake check evaluates them, with sops-nix stubbed, and checks that this page quotes them
verbatim. Merge them into your own flake and host configuration.

```nix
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
```

Done when `nix flake lock` succeeds in the host flake.

## 3. Set the required options and the secrets

Required, with no default: `address`, `operator.username`, `operator.email` and `operator.passwordFile`.

- `address` is the host name or IP that the Operator and the Agents type to reach the Ferro. It is pinned into Gitea's root URL
  (`http://<address>[:<port>]/gitea/`) and so into every clone URL and every link. Use a name or IP that the Operator's machine
  resolves: a name only the host resolves breaks the Operator's own clones and the links that Agents write in issues and pull requests.
  Runs reach Gitea on their own loopback, so Agents' `git` does not depend on it.
- `operator.username` must differ from `org` and from every Agent's name, ignoring case: Gitea users and organisations
  share one namespace.
- `port` is forwarded on every host address, so the default conflicts with anything that already listens on the host's port 80: set
  another `port` then. The host firewall stays closed to it until you open it (`networking.firewall.allowedTCPPorts`). The root URL is plain `http`.

Secrets live in files that never enter the Nix store:

- Every secret file is named by a string path inside `secretsDir` (default `/run/secrets`, where sops-nix puts its secrets). A path
  outside it, including a store path such as `./key` or `"${./key}"`, fails the evaluation.
- Only the files the options name are copied, root-only, into the VM on each start of the Ferro. Rotate a secret by changing the file and
  restarting `microvm@ferro`.
- A named file that is missing is skipped, and the Ferro still starts. The host's `journalctl -u ferromancer-secrets` names the file. What
  breaks depends on the file: a missing provider key leaves the Agents on that provider unhealthy; a missing web-search key leaves
  `web_search` failing; a missing `operator.passwordFile` fails the guest's `ferromancer-bootstrap` unit, so no Operator account exists and
  nobody can sign in. In the guest, `systemctl status ferromancer-bootstrap` shows it.
- sops-nix's `sops.secrets.<name>.path` is that string (default `/run/secrets/<name>`). Its defaults, owner root and mode 0400, suit the
  Ferro. sops-nix asserts that the host has a key source (`sops.age.keyFile`, as here, or the host's SSH key via `services.openssh`); see its README.

```nix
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
```

A Ferro with no Agents needs no provider: drop `providers` and `sops.secrets.ferro-anthropic-key`. Add a provider when the first Agent
needs it.

Create `secrets.yaml` and track it before the first evaluation: sops-nix refuses a `sops.defaultSopsFile` that does not exist, and a flake
sees only files that git tracks. Without it the evaluation fails with `Path 'secrets.yaml' does not exist in Git repository`; with an
untracked one, with Nix's advice to `git add` it.

```sh
sops secrets.yaml    # holds ferro-operator-password and ferro-anthropic-key
git add secrets.yaml
```

Done when this prints a `.drv` path and no error. A failed assertion prints its message instead; the messages name the option and the fix.

```sh
nix eval --raw .#nixosConfigurations.myhost.config.system.build.toplevel.drvPath
```

## 4. Size the Ferro

The VM is as big as `vm.*` says; its three volumes are sparse images in `/var/lib/microvms/ferro/` and take host disk as they fill. The
`vm.*` entries in [docs/options.md](options.md) give the defaults and what each volume holds.

- `vm.vcpu` and `vm.memory` are shared by Gitea, Postgres and every running Run, and no Run has a limit of its own. Raise both with
  `vm.maxConcurrentRuns`, which is also the number of Workspaces.
- `vm.memory = 2048` is refused: qemu hangs at exactly 2 GiB. 2047 or 2049 passes.
- Size `vm.workspacesSize` for all running Runs together: clones, build output and container images share it, with no limit per Run. A full
  Workspaces volume fails Runs and leaves Gitea and Postgres up. `vm.stateSize` and `vm.nixStoreSize` fill with the Ferro's repositories and
  with what Runs build.
- A volume's size applies only when its image is created. Choose the three sizes before the first start; a later change leaves the image as it is.

Done when this prints the sizes you chose, all three volumes included:

```sh
nix eval --json .#nixosConfigurations.myhost.config.services.ferromancer.vm
```

## 5. Rebuild

```sh
sudo nixos-rebuild switch --flake .#myhost
```

The first rebuild builds the Ferromancer package and the VM's system, which takes a while. The VM starts with the host
(`microvm@ferro.service`); the first boot also initialises Gitea and Postgres.

Done when `nixos-rebuild` exits 0 and `systemctl is-active microvm@ferro` prints `active`. When it fails or is inactive, read
`journalctl -u microvm@ferro -u ferromancer-secrets`; a missing secret file is named there.

## 6. Reach Gitea and sign in

Done when this prints `303` within a few minutes of the first boot: the backend answers and sends a browser to its sign-in. A `502`,
"connection refused" or a timeout means the VM is still booting, or the firewall is closed:

```sh
curl -s -o /dev/null -w '%{http_code}\n' http://ferro.example.com/
```

Done when the Operator signs in. The API accepts the Operator's username and password, and answers with Gitea's version as JSON
(`{"version":...}`):

```sh
curl -u alice http://ferro.example.com/gitea/api/v1/version   # curl asks for the password
```

The web interface is at `http://ferro.example.com/`: it redirects to `/auth/login`, which signs in through Gitea. Only Gitea
administrators may sign in, and the Operator is one. Gitea itself is at `/gitea/`, with the same account.

The Ferro is installed. Declare Agents with the [Agents guide](agents.md).
