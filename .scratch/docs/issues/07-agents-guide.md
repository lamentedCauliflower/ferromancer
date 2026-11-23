# 07: Agents guide

**What to build:** An external agent declaring Agents for an Operator can learn from one guide how an Agent is put together and what it can do. That covers prompt layering, default and added skills, extensions and MCP servers, providers and models, the per-Agent limits, each Role's Gitea powers, and what the Config Mirror publishes about every Agent. Every snippet is an evaluated file. The README map gains the Agents line. See the spec's "declaring Agents" stories.

**Blocked by:** 01 (Options reference generated and kept current), 02 (README becomes a map), 03 (Config Mirror shows the environment and each Agent's limits), 04 (The `ferro` skill)

**Status:** done

- [x] Explains prompt layering (Ferro base, then the Role's default, then the Agent's own), so an Agent's prompt holds only what is specific to it.
- [x] Lists each Role's default skills, `ferro` included as present for every Agent, and the three skill sources (GitHub pinned with a hash, built-in, inline).
- [x] Explains extensions and MCP servers, including that runtime dependencies are refused at build time.
- [x] Explains providers and models: built-in providers, a custom endpoint, the `<provider>/<model>` form, and the thinking level.
- [x] Explains the per-Agent limits by effect: the daily cost cap and the pause, the Run timeout, per-Agent concurrency against the global cap, and chat.
- [x] Summarises what each Role can and cannot do in Gitea, matching ADR 0002, and that `reportsTo` is display-only.
- [x] Warns that an Agent's prompt and description, along with its limits and model, are published to every Agent through the Config Mirror, so neither may hold a secret.
- [x] Links the options reference for each option rather than restating it.
- [x] Every snippet is a file evaluated by the existing assertion check with no failing assertion (one Agent per Role at least, one with a custom endpoint).
- [x] The README map gains one line for declaring an Agent.

## Notes

**Where it lives.** `docs/agents.md`; snippets are `nix/examples/agents/{roles,custom-endpoint,skills-and-tools}.nix`, each a stand-alone module declaring its own providers. The `assertions` check in `flake.nix` evaluates each as its own host (`hostBase` was split out of `hostWith` for this), requires that together they hold an Agent of every Role and a provider with `api`, builds each file's Agent bundles through the Config Mirror, and checks that `docs/agents.md` quotes each file verbatim (the install guide's mechanism). Red first: the check failed on the missing files, then on the missing page, before either existed. `docs/install.md`'s two Agents-guide mentions now link the page; the README map has its "Declaring an Agent" line.

**Decisions.**
- Options are named and linked to `options.md` at the top and in the sections, not restated; defaults and types stay in the reference. The Role default skills are listed because the ticket asks, though the `skills` option description also holds them.
- The GitHub-skill and npm-extension examples use real, fetched hashes (`mattpocock/skills` at a pinned commit, `pi-simplify` 0.2.3). `ask-operator` and `memory` are named as Chat-Run-only tools that no option removes; the excludable defaults are the five of `defaultExtensions.exclude`.
- The example Agents are shown with `anthropic/claude-*-5-5` ids that the pinned Pi (1.5.2) lists; `local/qwen/qwen3-coder-30b` is illustrative (an endpoint's ids are unchecked).

**Verified from code:** prompt order and `@operator@`/`@org@` substitution (`nix/bundle.nix`); Role default skills; `ferro` always in the bundle; runtime `dependencies` refused at build (`bundle.nix`); the Run's keys (`agent.nix`); cap pause until UTC midnight or Operator unpause, the Run failed on crossing (`src/supervisor.rs`, `src/agents.rs`); `timed_out` (`src/supervisor.rs`); chat 429/503/409 (`src/conversations.rs`); Role teams and branch rules (`src/provision.rs`, ADR 0002); mirror contents (`nix/guest.nix`); the unhealthy causes (`runtime_check`, `provision`) and the web badge and banner (`web/src/main.jsx`). Also built: the `researcher` bundle (wrong-hash failure checked by hand: the error shows `got: sha256-fc5+...`).

**Not verified.**
- That excluding `read` blocks every skill, including `ferro`: taken from the ticket; Pi loads a skill by the model reading its `SKILL.md`, which I did not run.
- That an endpoint that serves no key needs a placeholder `apiKeyFile`: inferred from `apiKeyFile` having no default and the empty-key health check.
- That a restart of `microvm@ferro` is what delivers a newly added key file to a running Ferro: from `ferromancer-secrets` copying on each VM start; no VM run.
- The Owner row ("push branches and open pull requests"): from the team's `repo.pulls`/`repo.code` write and the `**` push whitelist, and the Glossary's owner Rework; no live Gitea.
- No VM check was run; the module did not change.

**Checks (all pass):** `nix build .#checks.x86_64-linux.assertions`; `agent-assertions` and `pi-bundle` (run because `flake.nix`'s `hostWith` was refactored); `nix run .#options-doc` (no diff: no description touched).
