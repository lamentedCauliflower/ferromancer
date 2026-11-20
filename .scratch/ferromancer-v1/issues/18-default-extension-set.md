# 18: Default extension set

**What to build:** Every Agent gets a default extension set for rough parity with Claude Code: built-in MCP, todo, web search and fetch, and sub-agents. Plan mode and permission prompts are left out. Agents can opt out or add more.

**Blocked by:** 17 (Package skills and extensions)

**Status:** done

- [x] A default Agent's Run has the MCP, todo, web and sub-agent tools available (`web_search` once a Brave key is configured: see Notes)
- [x] An Agent can disable a default extension in Nix
- [x] Manual smoke test: a real model uses web fetch and a sub-agent in a Run (web fetch, sub-agent and todo; **web search not smoked**, no Brave key, see Notes)

## Notes

### Chosen set (researched 2026-11-20 against the npm registry, `.cache/research/pi/npm` and Pi 1.5.2's source)

Ticket 17's packaging refuses a package with runtime `dependencies`, which rules out most of the ecosystem (`pi-web-access` and its 291k weekly downloads, `@juicesharp/rpiv-todo`, every HTML-to-Markdown fetcher, `@fitchmultz/pi-subagents` at 2.4 MB). Chosen are dependency-free, MIT, single-purpose packages:

| Default | Source | Licence | Key | Notes |
|---|---|---|---|---|
| `mcp` | Pi 1.5.2's built-in `builtin:mcp` extension (docs/mcp.md), no package | MIT | none | Idle with no servers: `/mcp` is there, no tool until a server is declared. Left out with `-builtin:mcp` in `settings.json`. |
| `todo` | npm `@ravshansbox/pi-todo@2.0.4` (2026-11-01, adapted from Pi's `examples/extensions/todo.ts`) | MIT | none | `todo` tool and `/todos`. State is in tool-result details, no files. |
| `subagent` | npm `@ravshansbox/pi-subagent@2.13.0` (2026-11-16, adapted from Pi's `examples/extensions/subagent`) | MIT | none | `subagent` tool: single, parallel (8), chain. Each runs a `pi` child with the parent's provider, model and thinking level, so the sample agent files of Pi's example (hard-coded Anthropic models) are not needed. Depth capped at 2. |
| `web-search` | npm `@zeldrisho/pi-web-search@0.15.2` (2026-11-18) | MIT | **Brave Search key** (`BRAVE_SEARCH_API_KEY`) | `web_search`. Caches results in `$XDG_CACHE_HOME` or the home (the Workspace, wiped). Also reads a `.env` in the working directory for the key, harmless here. |
| `web-fetch` | Ferromancer's own, `nix/extensions/web-fetch` | MIT (ours) | none | `web_fetch`: Node `fetch` plus a regex tag stripper, 2 MB read cap, 50k characters out, 30 s timeout. No maintained dependency-free fetch package exists (all need turndown, jsdom, linkedom or defuddle; `@ollama/pi-web-search` is dependency-free but needs an Ollama key). It gives up readability and JavaScript pages (`ponytail:` comment); replace it with a pinned package once bundles can carry `node_modules`. |

Plan mode and permission prompts are not included (spec's non-goals).

### Opt out, add, MCP servers

- `defaultExtensions.exclude = [ "todo" "web-fetch" ];`, an enum of `mcp todo web-search web-fetch subagent`, like `tools.exclude`. `extensions = [ ... ]` still adds pinned packages. An excluded package is never fetched or built for that Agent.
- MCP servers: `mcpServers.<name> = { command, args, env, ... } | { url, headers, ... };` on the Agent, rendered as the bundle's `mcp.json` (Pi's own format, docs/mcp.md); `exposure = "direct"` declares the tools to the model (default `codemode`, which turns the `codemode` tool on). Ignored when `mcp` is excluded. The bundle sets `defaultProjectTrust = "never"`, so a cloned repo's `.pi/mcp.json` is never read. A stdio server's command must already be in the store or the guest (no install at Run time).
- Web search is wired like a provider key: `services.ferromancer.webSearch.apiKeyFile` (inside `secretsDir`, copied to the share like the others) is handed to each Run as the unit credential `web-search-key` and exported as `BRAVE_SEARCH_API_KEY` by `ferro-run`'s `withBundle`. Without it, no bundle has `web_search` (the bundle builder takes `webSearch = cfg.webSearchKeyFile != null`, since Pi 1.5.2 activates every extension tool on registration and only `--exclude-tools` on the command line removes one). A key file that is configured but empty leaves the tool registered and failing for want of a key.

### Firewall and secrets

- MCP stdio servers, `web_fetch`, `web_search` and sub-agent children are processes of the Run's own unit, as the pool user, inside the Run's pasta namespace and cgroup: ticket 73's rules apply to them as to `bash` and `curl` (no `10.0.2.2`, no guest addresses; Gitea only on the Run's own loopback port). An HTTP MCP server is outbound internet like any other.
- The Brave key is as readable to a Run's tools and code as the provider key (ticket 77's decision). MCP `${VAR}` in `env` and `headers` reads the Run's environment, so only the provider and Brave keys can be referenced; per-server secrets are not wired, and `mcpServers` values are in the world-readable store.
- A sub-agent's spend is in its own `pi` child's usage, not in the parent's `message_end` usage, so ticket 34's daily cost cap does not count it yet. The Run timeout and cgroup still bound it.

### Checks

- `pi-bundle`: a default Agent's `settings.json` `packages` are exactly the subagent, todo, web-search and web-fetch packages (read from each package's `package.json`) with no `-builtin:mcp`, an empty `mcp.json`, declared `mcpServers` rendered, and an Agent excluding `mcp` and `todo` lacks both.
- `pi-packages`: real Pi lists `todos` and the built-in `mcp` command next to the fixtures (the default packages are the real pinned ones there, fetched at build time; the fixtures stand in only for `@scope/...`).
- `default-extensions` (real Pi offline, mock model, `nix/tests/default-extensions.js`): the default bundle is offered `todo`, `subagent`, `web_fetch` and `web_search` and has `/mcp`; the lean one (mcp, todo, web-fetch excluded) is offered only `subagent` and `web_search`; a bundle built with no Brave key lacks `web_search`; a declared stdio MCP server's tool (`mcp__echo__ping`, `exposure = "direct"`) is offered.
- `runs` (VM, fake Pi): a Run's unit has the `web-search-key` credential, readable by its user only, and Pi's environment holds `BRAVE_SEARCH_API_KEY`.

### Manual smoke (2026-11-20, outside the VM)

Real Pi 1.5.2 in RPC mode with a default bundle built by `nix/bundle.nix` (no Brave key, so no `web_search`) for `deepseek/deepseek-flash` (thinking `low`), `FERRO_API_KEY` set from the Operator's key. Asked to fetch https://example.com, ask a sub-agent for 17 times 3, and list todos:
- Tools used: `web_fetch`, `subagent`, `todo`, in that order, each without error; the Run settled.
- Answer paraphrased: the heading is "Example Domain"; the sub-agent answered 51; the todo list is empty.
- About 6.7k tokens and $0.001 in the parent's usage (the sub-agent's own spend is not in it). The key appeared in neither stdout nor stderr.
- **Web search was not smoked**: there is no Brave key. A real `web_search` call with a key, and the key reaching a Run through `LoadCredential` on a real Ferro, are untested.
