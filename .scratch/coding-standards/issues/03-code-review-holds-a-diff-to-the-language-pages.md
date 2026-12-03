# 03: `code-review` holds a diff to the language pages

**What to build:** The `code-review` lens judges a diff against the repository's documented standards, the smell baseline and the repository's checks. It ignores the `coding-standards` pages every Agent now has. A Reviewer using the lens reads the page of each language the diff touches. It holds the diff to every rule on that page, at the same weight as a documented standard: a broken rule blocks. The repository still decides first, as the `coding-standards` skill says: a documented standard or lint configuration that settles a point differently overrides the page.

**Blocked by:** 02 (Every Agent has the `coding-standards` skill)

**Status:** done

- [x] The lens reads the `coding-standards` page for each language in the diff (Rust for `*.rs` and `Cargo.toml`; devenv for `devenv.nix` and `devenv.yaml`; each later page by its own triggers) before judging. It reads none for a language the diff does not touch.
- [x] Each page rule the diff breaks is a finding under `## Standards`, citing the page, the rule and `file:line`. It blocks: the review requests changes, as for a broken documented standard.
- [x] A rule the pull request description names, with a reason it does not apply, is judged on that reason. A reason the Reviewer accepts is no finding. A reason it rejects is a blocking finding that says why.
- [x] Where the repository's documented standards or lint configuration settle a point differently from a page, the repository's rule is the one applied and cited.
- [x] Each page's Done checklist is checked item by item, and every item is a verdict in the review.
- [x] The smell baseline is unchanged: a judgement call, never blocking.
- [x] The lens's completion criterion covers the pages: every page rule that touches the diff has a verdict.
- [x] The Agents guide's account of what the code lens looks for, and what blocks, says the same.
- [x] `skills-gt` and `pi-bundle` pass.

## Notes

All boxes ticked. The edit is in `nix/skills/code-review/SKILL.md` (a new "Language pages" paragraph, three small changes to the Standards pass, "What blocks" and the completion line) and one sentence of `docs/agents.md`.

- **Pages read by the diff** (box 1): the lens loads `coding-standards` and reads "the page of each language the diff touches (its triggers say which)". The Rust and devenv triggers are not copied into the lens: the `coding-standards` router lists them, so a later page (TypeScript, Python, Nix) needs no edit here. A language the diff does not touch "keeps its page closed".
- **Findings block** (box 2): a page rule is "a documented standard, at the same weight"; the Standards pass cites "the page and the rule" and `file:line`; "What blocks" names "a documented standard or page rule broken".
- **Reason in the description** (box 3): judged on the reason; accepted is no finding, rejected is a finding that says why; a rejected reason is listed under "What blocks".
- **Repository first** (box 4): "where its documented standards or lint configuration settle a point differently, apply and cite the repository's rule", as the `coding-standards` router says.
- **Done checklist** (box 5): "Check the page's Done list item by item, and give each item a verdict."
- **Smell baseline** (box 6): untouched, the paragraph and list are as before; "Smells alone never block" is unchanged.
- **Completion criterion** (box 7): "Done when every documented standard and every page rule that touches the diff has a verdict."
- **Agents guide** (box 8): the `review` paragraph of `docs/agents.md` now lists the page of each language the diff touches among what `code-review` looks for, and says a broken page rule blocks like a documented standard.
- **Checks** (box 9): `nix build .#checks.x86_64-linux.skills-gt .#checks.x86_64-linux.pi-bundle` exited 0 (both built; `pi-bundle` printed its `true` lines). `flake.nix` holds no assertion on the `code-review` text, only on its presence in bundles.
- **Not done / for the reviewer**: no other check was run. The Done list items include pre-push ones such as "each new dependency is named in the pull request description"; the lens leaves the reviewer to read those against the description.
