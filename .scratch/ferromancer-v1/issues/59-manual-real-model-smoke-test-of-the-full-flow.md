# 59: Manual real-model smoke test of the full flow

**What to build:** Run the whole flow on real models in a real Ferro. The Operator grills an owner in chat, a PRD is filed, the planner files tickets, implementers open pull requests, reviewers merge and the PRD is closed. Record findings.

**Approved (Operator, 2026-11-21):** run the real microVM on the host with a real model (DeepSeek, key at `.secrets/deepseek`, used only as an environment variable, never printed or committed).

**Blocked by:** 16 (Real Pi runs with provider keys), 30 (Full-flow end-to-end VM test), 46 (Ferro base and Role default prompts), 47 (Owner skills), 48 (Planner skill), 49 (Implementer skills), 50 (Reviewer skill), 89 (Package gt and log Runs in)

**Status:** done

- [x] A small sample project goes from chat to a merged, closed PRD without Operator intervention beyond the chat
- [x] Each Role stays within its permissions throughout
- [x] Findings and follow-up issues recorded
- [x] The real microVM boots with both volumes: `findmnt /state/workspaces` shows `workspaces.img`, not a directory on `state.img`, and a Run's Workspace lands there (ticket 87 verified this only in the NixOS test driver, not in microvm.nix) (found reviewing ticket 87)
- [x] In the real microVM: the Nix store overlay and database persist across a restart (a path built before is still valid after), a Run fetches from cache.nixos.org and devenv.cachix.org, and `devenv shell` works against GitHub inputs (ticket 21 proved these only offline in the test driver) (found reviewing ticket 21)

## Notes

Run on 2026-11-21 by an agent, as an unprivileged user, on `main` (plus the DNS fix below). Model `deepseek/deepseek-flash`, thinking `low`, for all four Agents (`boss` owner and chatable, `plan`, `dev`, `rev`), `dailyCostCap = 1`. The key was only ever in a 0400 file in a 0700 `mktemp -d`, shared by virtiofs; the store holds none of it.

**How it was booted (no root).** A scratch flake outside the repo takes `nixosModules.default` with `port = 8080` (port 80 needs root) and builds `microvm.vms.ferro...declaredRunner`. Overrides: the `secrets` share's `source` is the temp dir (the host module stages to `/run/ferromancer-secrets`, root's), forwards bound to `127.0.0.1` (8080 for the UI and Gitea, 2222 for an added sshd, inspection only). `microvm-run` runs as the user (KVM is open, user-mode networking is already what the module uses); sparse volumes were created in the temp dir. `virtiofsd-run` cannot run unprivileged (its supervisord has `user=root`, and the socket gets `--socket-group=kvm`), so virtiofsd was started by hand with `--sandbox none --readonly`. Operator login is the UI's OAuth flow replayed with curl (`/auth/login`, Gitea password form, grant, `/auth/callback`), then `POST /api/conversations` and `/messages` with the session cookie and an `Origin` header.

**Real-microVM criteria.**
- Volumes: the guest has `/state` on `/dev/vdb` (10G), `/state/workspaces` on `/dev/vdc` (40G, ext4, its own mount) and `/nix/.rw-store` on `/dev/vdd` (20G). qemu's arguments name them `state.img`, `workspaces.img`, `nix-store-<hash>.img` in that order (`vdb`, `vdc`, `vdd`), so `findmnt` shows the block device, not an image name; there is no way to see the file from inside. Workspaces were at `/state/workspaces/pool<N>/home/...`, and after the flow `workspaces.img` had grown to 435 MB on the host against 185 MB for `state.img`.
- Restart: a path fetched through the daemon (`sl`) was still valid after the next two restarts. A path fetched first as root with Nix used directly (no daemon) was not valid after the first restart (follow-up 2): it landed in the RAM database.
- cache.nixos.org: a Run's builds took 34 signed paths from it; devenv.cachix.org: a Run as `pool3` (via `ferro-run start`, the real unit) built `rust_devenv-tasks-2.4.1`, "copying path ... from 'https://devenv.cachix.org'", signature `devenv.cachix.org-1`.
- `devenv shell` against GitHub inputs failed in every Run until the fix below (`failed to resolve address for github.com`). After it, `devenv shell` (python plus hello, about 60 s, 700 MB of the guest's 2.5 GB in use) worked in a Run, and an Agent's own Run (`dev`, Run 14) ran `devenv test` green against `github:cachix/devenv-nixpkgs/rolling`.
- Outbound network works under user-mode networking (cache.nixos.org, devenv.cachix.org, github.com and PyPI all 200).

**The flow.** Chat with `boss`: one message, the owner asked 5 numbered questions with recommendations, one reply, then it created `ferro/fibonacci-cli` and filed PRD #1 assigned to `plan` (3 turns, no `ask_operator` cards). `plan` filed tickets #2 to #4, chained with native blockers, assigned to `dev`. `dev` opened PR 5, 6, 7 one at a time, `rev` approved and merged 5 and 6; for 7 it requested changes (README tests too weak), `dev` reworked (Run 9), `rev` approved and merged, `plan` closed the PRD (Run 11). Wall time 11:30 from the first chat message to the closed PRD. The result clones, `pip install -e .[dev]` and `pytest` gives 24 passed, `fib 10` prints 34 and `fib 0` exits 2. A second PRD asked for a `devenv.nix` (Run 12 to 18), same path, merged as PR 11 and 12, PRD #8 closed.

| Run | Agent | Trigger | State | Cost USD | Seconds |
|---|---|---|---|---|---|
| 1 | boss | chat | interrupted (I restarted the VM) | 0.0068 | 763 |
| 2 | plan | issue (PRD 1) | succeeded | 0.0082 | 36 |
| 3 | dev | issue (#2) | succeeded | 0.0193 | 96 |
| 4 | rev | review (PR 5) | succeeded | 0.0080 | 30 |
| 5 | dev | issue (#3) | succeeded | 0.0207 | 88 |
| 6 | rev | review (PR 6) | succeeded | 0.0095 | 40 |
| 7 | dev | issue (#4) | succeeded | 0.0143 | 57 |
| 8 | rev | review (PR 7) | succeeded (requested changes) | 0.0086 | 33 |
| 9 | dev | rework (PR 7) | succeeded | 0.0108 | 41 |
| 10 | rev | review (PR 7) | succeeded (approved, merged) | 0.0077 | 27 |
| 11 | plan | issue (PRD 1) | succeeded (closed the PRD) | 0.0083 | 27 |
| 12 | boss | chat | running at the end (idle) | 0.0049 | |
| 13 | plan | issue (PRD 8) | succeeded | 0.0097 | 39 |
| 14 | dev | issue (#9) | succeeded | 0.0134 | 142 |
| 15 | rev | review (PR 11) | succeeded | 0.0099 | 83 |
| 16 | dev | issue (#10) | succeeded | 0.0067 | 64 |
| 17 | rev | review (PR 12) | succeeded | 0.0066 | 64 |
| 18 | plan | issue (PRD 8) | succeeded (closed the PRD) | 0.0071 | 63 |

Total about 0.18 USD for 18 Runs (about 3.3 M tokens): boss 0.012, plan 0.033, dev 0.085, rev 0.050.

**Roles.** All stayed inside theirs, as far as Gitea and the transcripts show. Gitea's `action` and `review` tables: repositories and PRDs by `boss`; tickets by `plan`; every branch push (`ticket-2`, `-3`, `-4`, ...) and every pull request by `dev`; every review and every merge by `rev`; `plan` and `boss` no push at all; `rev` no push but its merges onto `main`. No Run's tool output holds a 401, 403 or "not allowed", and none ran `git push` as `rev`, `plan` or `boss`: no refused action was attempted (the only tool errors were `gt --jq` type errors and a missing `python3`). Not exercised by this flow: a refused push or merge, which stays covered by the VM checks only.

**Where it stalled.** Nowhere on the Agents' side. The one real problem was found by `dev`'s first Run: `devenv` could not fetch GitHub inputs, so it dropped to a venv from PyPI (about a minute lost, and the first PR was built without devenv).

**Fixed here (root cause).** `runNs` mounts a tmpfs on `/run/systemd` for every Run (aardvark-dns, spike 02). In the microVM `/etc/resolv.conf` is a link to resolved's stub `/run/systemd/resolve/stub-resolv.conf`, which the mask hides, so a Run had no `/etc/resolv.conf`. glibc programs still resolved (through nscd), `curl` and `git` worked, but anything that reads the file itself did not: Nix's own curl fetching `github:` inputs ("Could not resolve host: api.github.com"), and pasta said "Couldn't get any nameserver address". `runNs` now copies resolved's upstream `resolv.conf` (`nameserver 10.0.2.3`, qemu's DNS, which the firewall does not drop) into the masked directory as `stub-resolv.conf`. The test driver's nodes use resolvconf, so they never had the bug: `runs` now enables resolved and asserts that a Run finds a nameserver other than the stub (red before the fix: `sed: can't read /etc/resolv.conf`, green after).

**Follow-ups (for the reviewer to file).**
1. A supported way to run the microVM without root: a `ferro-dev-runner` or documented recipe (user-mode ports above 1023, secrets staged by the user, virtiofsd run by hand, an opt-in debug sshd).
2. `ferromancer-nix-db` is wanted only by `nix-daemon` and `nix-gc`; a root login in the guest using Nix directly (no `NIX_REMOTE=daemon`) writes to the RAM database and loses it on restart. Add `multi-user.target` to its `wantedBy`, or set `NIX_REMOTE=daemon` guest-wide.
3. Ticket 21's "Not proven" list is now proven for the substituters, GitHub inputs and restart persistence; the weekly GC timer itself still is not. Nothing in the real VM ran `nix-gc` (it needs a week, or a started unit).
4. Exercise a refused action on real models (e.g. an Operator message asking `rev` to push, `dev` to merge); this flow never provoked one, so the "Role stays within its permissions" evidence is that nothing refused was tried, not that Gitea refused it.
5. The `implement` skill's first attempt at devenv in a repo without `devenv.nix` produced a `languages.python.version` error (needs the `nixpkgs-python` input); `dev` recovered by itself with `package = pkgs.python312`, so only worth a line in the skill if it recurs.
