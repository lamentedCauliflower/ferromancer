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

`nix run .#e2e-host` boots that same dev Ferro and checks it from the host: the backend at `/`, Gitea at `/gitea/`, and a
clone and push through the forwarded port as the Operator (`op`), which also proves the secrets share reached the guest;
then it restarts the VM on the same directory and checks the clone is still there. It makes its own throwaway state and
secrets directories and needs `/dev/kvm`.

### Bring your own Agents and providers

`nix run .#dev-vm` boots no Agents and only the `anthropic` provider. To boot your own, declare them in a Nix file outside this
repo (`nix/dev-vm-example.nix` is one Agent on DeepSeek) and take the app from this flake's `lib`, which merges that file over the
dev VM:

```sh
# from the directory holding my-ferro.nix (`--expr` takes the attribute path to run, hence `default`)
nix run --impure --expr \
  '{ default = (builtins.getFlake "/path/to/your/ferromancer").lib.x86_64-linux.devVm ./my-ferro.nix; }' \
  default -- --dir ~/ferro-dev/state --secrets ~/ferro-dev/secrets
```

```nix
# my-ferro.nix: a secret file name is a name under `/secrets`, the directory `--secrets` gives at run time
{ ... }:
{
  services.ferromancer = {
    providers.deepseek.apiKeyFile = "/secrets/deepseek"; # the file `deepseek` in ~/ferro-dev/secrets
    agents.dev = {
      role = "implementer";
      description = "Implements tickets on DeepSeek.";
      model = "deepseek/deepseek-flash";
      thinking = "low";
      dailyCostCap = 1;
    };
  };
}
```

From your own flake, the same as one package (`nix run . -- --dir ... --secrets ...`):

```nix
{
  inputs.ferromancer.url = "git+https://gitea.luna.monkeymeat.xyz/isaac/ferromancer"; # any flake reference to a checkout
  outputs = { self, ferromancer }: {
    packages.x86_64-linux.default = ferromancer.lib.x86_64-linux.devVm ./my-ferro.nix;
  };
}
```

A secret file name must be under `/secrets` (the `secretsDir` placeholder) and may be missing: a store path or any other path fails
the eval with an assertion, so neither a secret nor its real path ever reaches the Nix store.

## Testing

Run the cheapest tier that covers the change, then the next one up. Times are on a 16-core machine; the "before" column is ticket 110's
baseline, at `74f8fca`. The two cargo rows are warm second runs of each tier (installed, built, cache warm), not a first run after a change; the
two Nix rows are after a one-line change to `src/main.rs`, which makes a new package, so every check runs.

| Tier | Command | What it catches | Before | After |
|---|---|---|---|---|
| Unit tests | `devenv shell -- cargo test -- --skip testgitea::` | the pure logic and the SQL, each test against a throwaway Postgres (`src/testdb.rs`) | 9.6 s (the whole `cargo test`: there was no scenario tier) | 4.4 s |
| Scenario tests | `devenv shell -- cargo test testgitea::` | the scheduler, review, Rework, the caps and the delivery flow end to end, against a real Gitea outside any VM (`src/testgitea.rs`) | — (in VMs: `sweep`, `review`, `rework-cap`, `caps`, `flow` took 200–350 s each) | 49 s |
| One VM check | `time nix build .#checks.x86_64-linux.<name>` | the whole Ferro in a VM. `nix/boot-test.nix` lists the checks and what each covers | 276 s (`boot`, package included) | 150 s (17 s package + 133 s `boot`) |
| Full suite | `time nix flake check -L --keep-going` | all of the above. A line *starting* with `error:` means something failed, whatever the exit code: a passing `-L` log still has Gitea's and the VMs' own `error:` lines | 694 s (11 m 34) | 419 s (7 min) |

`devenv shell -- cargo test` is both cargo tiers together (~53 s), and the `cargo-test` flake check is the same two tiers in the Nix sandbox where
the guest's own Gitea and Postgres are (about 70 s, a no-op once built).

- A change to the scheduler, review, Rework, the caps or the delivery flow is covered by the scenario tier: run it before a VM check.
- Nix skips a check it has already built; `nix build --rebuild` runs it again (the VM driver prints `(finished: run the VM test script, in N seconds)`).
  A new, untracked file is invisible to the flake until `git add -N`.
- `cargo-test` is the one check `--rebuild` cannot re-run cleanly: it exits 1 whichever way the tests went, at its output tarball, which is not
  bit-for-bit reproducible (`error: derivation ... may not be deterministic: output ... differs`) after the tests ran green. Rerun it with
  `devenv shell -- cargo test`, or `nix build -L --rebuild .#checks.x86_64-linux.cargo-test` and read the tests' own `test result:` lines in that log.
