---
name: code-review
description: The code lens of a pull request review - judge the diff against this repository's documented standards, the coding-standards page of each language it touches, the smell baseline and its own checks. Use with the review skill when the pull request you review changes code.
---

# Code review

A lens for the `review` skill: it says what a review of code looks for and what blocks. The `review` skill reads the pull request, does the Spec pass and submits the review; this skill is its step 2 for code. Your findings go under the heading `## Standards`.

The standards are every file that documents how code is written here: `AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`, `CODING_STANDARDS.md`, `GLOSSARY.md`, `docs/adr/`, and the lint and format configuration. Run the repository's own checks (tests, lint, typecheck) in its environment, `devenv shell -- <command>` when it has a `devenv.nix`; a failing check is a finding.

**Language pages.** Load the `coding-standards` skill and, before judging, read the page of each language the diff touches (its triggers say which); a language the diff does not touch keeps its page closed. Every rule on a page is a documented standard, at the same weight. The repository still decides first, as that skill says: where its documented standards or lint configuration settle a point differently, apply and cite the repository's rule. Check the page's Done list item by item, and give each item a verdict. When the pull request description names a rule with a reason it does not apply, judge the reason: an accepted one is no finding, a rejected one is a finding that says why.

**Standards pass.** Report every place the diff breaks a documented standard or a page rule, citing the standard (for a page, the page and the rule) and `file:line`. Then the **smell baseline**, which applies even when a repository documents nothing: always a judgement call ("possible Feature Envy"), never a hard violation, overridden by any documented standard that endorses the pattern, and skipped when tooling already enforces it.

- **Mysterious Name**: a name that does not reveal what it does or holds. Rename; no honest name means a murky design.
- **Duplicated Code**: one logic shape in several hunks. Extract and call it from each.
- **Feature Envy**: a method that reaches into another object's data more than its own. Move it to the data.
- **Data Clumps**: the same few fields travelling together. Bundle them into a type.
- **Primitive Obsession**: a primitive standing in for a domain concept. Give it a small type.
- **Repeated Switches**: the same cascade on one type at several sites. Replace with polymorphism or one shared map.
- **Shotgun Surgery**: one logical change scattered over many files. Gather what changes together.
- **Divergent Change**: one module edited for several unrelated reasons. Split it.
- **Speculative Generality**: abstraction or hooks for needs the ticket lacks. Delete until a need shows.
- **Message Chains**: long `a.b().c().d()` navigation. Hide the walk behind one method.
- **Middle Man**: a function that only delegates. Call the target directly.

**What blocks:** a documented standard or page rule broken, a rejected reason, or a red check. A missing import or a formatting slip is a requested change like any other. Smells alone never block.

Done when every documented standard and every page rule that touches the diff has a verdict.
