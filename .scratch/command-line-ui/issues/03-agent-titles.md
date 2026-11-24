# 03: Agent Titles

**What to build:** The Operator can give an Agent an optional Title in its Nix config, for example "Lead planner" (see **Title** in GLOSSARY.md: display-only, never a Role). The tree of lights and the `agents` list show it under the Agent's name, falling back to the Role when there is none. Each light's accessible name now carries its state, so state is never only a colour.

**Blocked by:** 02 (the line over the field)

**Status:** done

- [x] New option `agents.<name>.title`: null or string, default null. Its description says it is display-only and grants nothing, and `docs/options.md` is regenerated.
- [x] The Title reaches the Config Mirror alongside `reportsTo`, and `GET /api/agents` and `GET /api/agents/{name}` return `title` (null when unset).
- [x] A light and an `agents` row show the Title, or the Role when the Title is null.
- [x] Each light's accessible name is "name, Title-or-Role: state", with the state being working, idle, paused or broken.
- [x] A Rust handler test covers `title` in both Agent responses, set and unset. A Nix check shows that a config with `title` set evaluates. The browser check covers the Title, the Role fallback and the accessible names.

## Notes

- `agents.<name>.title` (`nix/agent.nix`): null or string, default null; its description says display-only, grants nothing, not the Role. `docs/options.md` regenerated with `nix run .#options-doc`; `docs/agents.md` gains a `title` bullet beside `reportsTo`.
- Flow: the backend reads the whole `agents` attrset as JSON (`nix/guest.nix`), so only `Agent.title: Option<String>` (`src/provision.rs`) and `Summary.title` (`src/agents.rs`) were needed; the detail response flattens the Summary, so both responses carry it, null when unset. The Config Mirror's `agents/<name>.md` gets a `- Title:` line (`none` when unset), beside `Reports to`.
- Web: a light's name and caption, and its accessible name `name, Title-or-Role: state`, use `a.title ?? a.role` (`web/src/shell.jsx`). The old Agent list (`web/src/main.jsx`) gets a Title column showing the same; ticket 04 replaces that list.
- Checks: Rust `agents::tests::both_agent_responses_carry_the_title` (the router in-process via `oneshot`, a throwaway Postgres, a Title set and unset in list and detail); `agent-assertions` (a Title set and null evaluate) and `assertions` (the mirror of `capped` has `- Title: Lead planner`, `loose` `- Title: none`) in `flake.nix`; `nix/tests/question-card.js` (boss has a Title, the others fall back to the Role, in the lights' captions, accessible names, and the `/agents` table).
- Ran: red first for each: the Rust test failed with `left: (None, None)`; `agent-assertions` failed with `The option ...agents.dev.title does not exist`; `question-card` timed out waiting for `boss, Lead planner: working`. Green after: `devenv shell -- cargo test -- --skip testgitea::` (all pass), `nix build` of `agent-assertions`, `assertions`, `options-doc`, and `question-card` (`question card: ok`).
- Not exercised: the VM checks (`nix/boot-test/boot.py` still asserts `Reports to:` only; the mirror's Title line is covered by the `assertions` evaluation).
