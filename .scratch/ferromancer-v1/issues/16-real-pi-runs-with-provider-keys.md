# 16: Real Pi runs with provider keys

**What to build:** Task Runs use real, pinned Pi in RPC mode with the Agent's bundle. Provider keys from the secrets share are injected as environment variables into the Run's unit only.

**Blocked by:** 07 (Secrets share into the guest), 14 (Sweep starts a Task Run from an assigned issue), 15 (Pi bundle builder), 63 (Provisioning isolates failing Agents)

**Status:** done

- [x] Pi is pinned through its flake and runs offline with respect to installs
- [x] A Run's environment contains its provider key, and other Runs and pool users can't see it
- [ ] Manual smoke test: a real model, assigned an issue, posts a sensible comment and the Run records tokens and cost
- [x] An Agent with a missing key file or an unknown model is marked unhealthy and skipped, not crashing Ferromancer
- [x] The Run's key is exposed to Pi as `FERRO_API_KEY`, which ticket 15's `models.json` names as `apiKey` for every provider; built-in providers also get their native variable if Pi ignores `models.json` for them (found reviewing ticket 15)
- [x] Pi's own session files go to the state volume (e.g. `PI_CODING_AGENT_SESSION_DIR`) or are discarded, not left growing in `/run/<pool user>/pi-agent` on tmpfs (RAM); whichever is chosen, the backend's `runs_dir` transcript stays the record (found reviewing ticket 15)

## Manual smoke test

Needs a real Ferro on a host and a real provider key. Nothing here is covered by the VM test, which uses the fake Pi.

1. Put the provider's API key in a host secret file inside `services.ferromancer.secretsDir` (sops-nix: `sops.secrets.anthropic`). Declare it and an Agent that uses it, with a model id Pi's catalogue has for that provider (`pi --list-models` on any machine):
   ```nix
   services.ferromancer.providers.anthropic.apiKeyFile = config.sops.secrets.anthropic.path;
   services.ferromancer.agents.dev = { role = "implementer"; description = "builds"; model = "anthropic/<model id>"; };
   ```
2. Rebuild the host and restart the Ferro (`systemctl restart microvm@ferro`), so the key is copied into the share. Wait a minute for provisioning.
3. In Gitea (`http://<address>/gitea/`, as the Operator), create a repository `smoke` in the `ferro` org with a README, then an issue "Add hello.txt containing the word hello and comment when done", assigned to `dev`.
4. Within one sweep (60 s by default) a Run for `dev` starts. Open the UI (`http://<address>/`, sign in with Gitea) and the Run's page.
5. Check:
   - The Run ends `succeeded` with exit reason `settled`, and its transcript shows real model output and tool calls.
   - `dev` posted a sensible comment on the issue, and pushed a branch.
   - The Run page shows non-zero Tokens and a Cost in line with the provider's price list for that model.
   - The key does not appear in the transcript or the Gitea comments.
6. Negative checks, one at a time, each followed by a restart and an assigned issue as in step 3: a model id the provider does not have, and an `apiKeyFile` for a file that does not exist. Each time no Run starts for the Agent, the other Agents and the backend stay up, and Ferromancer's journal says `Agent dev is unhealthy: ...` with the reason.

### Partial smoke result (2026-11-20, outside the VM)

Real Pi 1.5.2 (the pinned store path) ran in RPC mode with a hand-made bundle matching `nix/bundle.nix`'s output for a `deepseek/deepseek-flash` implementer (thinking `low`), with `FERRO_API_KEY` set from the Operator's DeepSeek key and the Ferro telemetry env vars. It was asked to create `hello.txt` in a scratch git repo:
- DeepSeek is a built-in Pi provider. `models.json` `apiKey: "$FERRO_API_KEY"` worked with no `baseUrl` or `DEEPSEEK_API_KEY`.
- It called the `write` tool, created `hello.txt` containing `hello`, replied "Created hello.txt with the word \"hello\".", and settled (`agent_settled`).
- Usage was reported on each assistant `message_end` as `totalTokens` and `cost.total` (about 10k tokens, about $0.0017), the shape `runs.rs` sums.
- The key never appeared in the event stream.
Still to do on a real Ferro: steps 1-6 above (sweep, Workspace, Gitea comment, UI).
