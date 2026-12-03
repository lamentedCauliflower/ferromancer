# 03: `code-review` holds a diff to the language pages

**What to build:** The `code-review` lens judges a diff against the repository's documented standards, the smell baseline and the repository's checks. It ignores the `coding-standards` pages every Agent now has. A Reviewer using the lens reads the page of each language the diff touches. It holds the diff to every rule on that page, at the same weight as a documented standard: a broken rule blocks. The repository still decides first, as the `coding-standards` skill says: a documented standard or lint configuration that settles a point differently overrides the page.

**Blocked by:** 02 (Every Agent has the `coding-standards` skill)

**Status:** ready-for-agent

- [ ] The lens reads the `coding-standards` page for each language in the diff (Rust for `*.rs` and `Cargo.toml`; devenv for `devenv.nix` and `devenv.yaml`; each later page by its own triggers) before judging. It reads none for a language the diff does not touch.
- [ ] Each page rule the diff breaks is a finding under `## Standards`, citing the page, the rule and `file:line`. It blocks: the review requests changes, as for a broken documented standard.
- [ ] A rule the pull request description names, with a reason it does not apply, is judged on that reason. A reason the Reviewer accepts is no finding. A reason it rejects is a blocking finding that says why.
- [ ] Where the repository's documented standards or lint configuration settle a point differently from a page, the repository's rule is the one applied and cited.
- [ ] Each page's Done checklist is checked item by item, and every item is a verdict in the review.
- [ ] The smell baseline is unchanged: a judgement call, never blocking.
- [ ] The lens's completion criterion covers the pages: every page rule that touches the diff has a verdict.
- [ ] The Agents guide's account of what the code lens looks for, and what blocks, says the same.
- [ ] `skills-gt` and `pi-bundle` pass.
