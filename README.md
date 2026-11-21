# Ferromancer

A focused code factory: Agents defined in Nix run the Pi harness inside a microVM and coordinate solely through a private Gitea
instance. The vocabulary is in [GLOSSARY.md](GLOSSARY.md).

## Run a Ferro as an ordinary user

`.#dev-vm` boots the real Ferro (Gitea, Postgres and the backend with its UI) on this machine, without root and without touching
the host's configuration. It needs `/dev/kvm`; user-mode networking forwards one port on the host's loopback, and the secret files
are read only at run time (they never enter the Nix store).

```sh
mkdir -p ~/ferro-dev/secrets
echo 'a long Operator password' > ~/ferro-dev/secrets/op
echo 'sk-ant-...' > ~/ferro-dev/secrets/anthropic   # optional: the provider key for `anthropic` Agents
chmod 600 ~/ferro-dev/secrets/*
nix run .#dev-vm -- --dir ~/ferro-dev/state --secrets ~/ferro-dev/secrets
```

- Port: only `127.0.0.1:8080`. The UI is at <http://localhost:8080/>, Gitea at <http://localhost:8080/gitea/> (sign in as `op`
  with the password from `secrets/op`).
- Secrets: `secrets/op` is the Operator's Gitea password and `secrets/anthropic` a provider key. That whole directory is shared
  read-only into the VM (the guest reads only those two); it never enters the Nix store, and either file may be missing.
- State: `--dir` holds the three volume images (`state.img`, `workspaces.img`, `nix-store-*.img`), the VM's sockets and nothing
  else secret. Deleting it starts from scratch. One VM per directory.
- The terminal is the guest's serial console, already logged in as root, for `findmnt /state/workspaces` or `journalctl -b`.
- Ctrl-C stops the VM and virtiofsd.
