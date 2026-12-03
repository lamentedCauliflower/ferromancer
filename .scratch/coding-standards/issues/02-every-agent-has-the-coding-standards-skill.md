# 02: Every Agent has the `coding-standards` skill

**What to build:** The `coding-standards` skill is built in, with a page per language of preferred patterns and anti-patterns. v1 has `rust.md` and `devenv.md`. Today an Agent has it only when it declares it as a `builtin`. Every Agent writes, reworks or reviews code at some point, or files work for those who do. So the skill joins `ferro` in every Agent's bundle, whatever the Agent's Role, skills or exclusion options, and no option removes it. Follow the `ferro` skill's ticket (`docs/04`) for where each piece goes.

**Blocked by:** 01 (Negated assertions in the bundle check fail when they match), so the bundle's scan for GitHub tooling really covers the skill's pages.

**Status:** done

- [x] The skill is in every Agent's bundle, whatever its Role, skills or exclusion options. An eval assertion shows it for each Role, with every exclusion option used up.
- [x] Each bundle holds all the skill's pages beside its `SKILL.md`: `rust.md`, `devenv.md` and any later page. A build assertion fails when a page is missing.
- [x] No option adds or removes it: `coding-standards` leaves the list of valid `builtin` names, as `ferro` does. An Agent that declared it since v1 either gets one copy, or fails evaluation with a message saying every Agent has it. Say which in the Notes, and why.
- [x] The Config Mirror's `Skills:` line lists it for every Agent.
- [x] The boot check's listing of a Run's skills shows `coding-standards`, and its `SKILL.md` and pages are readable from the Workspace.
- [x] The Agents guide's Skills section says every Agent has it, beside `ferro`, and what it is for. The `skills` option description says the same, and the options reference is regenerated.
- [x] `pi-bundle`, `assertions`, `agent-assertions`, `options-doc`, `skills-gt` and `pi-packages` pass, and so do the `runs` and `boot` VM checks.

## Notes

All boxes ticked. The mechanism is `ferro`'s: `nix/bundle.nix` puts `codingStandardsSkill` (the built-in directory `nix/skills/coding-standards`, as a `builtin` skill is built) in every bundle's `skills` right after `ferroSkill`, outside the Role defaults, `skills` and the exclusion options. Because it is the whole directory, every page, `rust.md`, `devenv.md` and any later one, comes with `SKILL.md` and needs no list to keep up to date.

- **In every bundle** (box 1): `pi-bundle`'s eval assertion now requires `ferro` and `coding-standards` in `skillNames` of every bundle, which includes the four `lean-<role>` Agents with `tools.exclude` and `defaultExtensions.exclude` used up. The listings of the `dev`, `rev`, `boss` and `plan` bundles' `skills` start with `coding-standards`. `pi-bundle` passes.
- **Pages** (box 2): for each bundle `diff -r nix/skills/coding-standards <bundle>/skills/coding-standards` and `test -r .../SKILL.md`. Negative check: with the bundle holding only `SKILL.md` and `rust.md`, `pi-bundle` failed with `Only in ...-coding-standards: devenv.md`; reverted.
- **Declared since v1** (box 3): `coding-standards` is out of the `builtin` name list (`nix/agent.nix`), as `ferro` is. An Agent that declares it **fails evaluation**, with `services.ferromancer.agents.<name>.skills: `ferro` and `coding-standards` are not declared: every Agent has them, and no option adds or removes them. Remove the entry.` (an assertion in `nix/host.nix`). Why fail and not silently take one copy: the entry would be a dead line suggesting the option does something, and a build with two `coding-standards` entries in the linkFarm is broken anyway; a message that names the line to remove costs the Operator one edit. `assertions` has a case for each name and one showing `code-review` and an inline skill stay valid. Scope creep to flag: the same assertion also covers `ferro`, which until now was silently built as a duplicate when declared.
- **Config Mirror** (box 4): `Skills:` is `ferro, coding-standards, ...` for every Agent, expected in `nix/boot-test/boot.py` for `dev` and `boss`; `boot` passes.
- **Boot check** (box 5): the `ls skills` step of the `runs` check (`nix/boot-test.nix`) also prints line 2 of `coding-standards/SKILL.md` and line 1 of `rust.md` and `devenv.md`; `runs.py` expects the listing with `coding-standards` and `name: coding-standards`, `# Rust`, `# devenv`.
- **Docs** (box 6): `docs/agents.md` Skills section says every Agent has `coding-standards` beside `ferro`, what it is for, and that declaring either is an error; the `skills` option description says the same; `docs/options.md` regenerated with `nix run .#options-doc`.
- **Checks** (box 7), each built and exited 0: `pi-bundle`, `assertions`, `agent-assertions`, `options-doc`, `skills-gt`, `pi-packages` (its expected skill list in `nix/pi-packages-test.nix` gained `skill:coding-standards`, so real Pi loads the skill; the first run failed on that list, as expected), and the VM checks `runs` (543 s wall) and `boot` (127 s wall).
- Not run: `cargo test` and the rest of the suite.
