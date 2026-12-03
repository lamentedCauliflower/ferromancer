# 06: Python page

**What to build:** A Python page in the `coding-standards` skill, at the depth of the Rust page. The Rust page sets the shape:
- the checks to run when a repository documents none;
- project setup (`pyproject.toml`, uv);
- libraries to reach for (a table of need, library and how);
- dependencies, naming and comments, type hints and the type checker, errors, async, security and tests;
- a Done checklist.

Each rule leads with its target, and each anti-pattern is named with its replacement. Research the toolchain versions an Agent actually gets (devenv's `languages.python` with uv at the pinned nixpkgs), and primary sources only. Check every claim in a scratch project before it goes on the page. Written with the writing-for-agents discipline.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The page covers every section the Rust page has, with rules specific to Python: exact tools, libraries, checker and linter settings, commands and thresholds, not general advice.
- [ ] Every command, configuration snippet and version claim was run or checked in a scratch project with the Ferro's own toolchain. The Notes record the versions and what was run.
- [ ] Nothing restates the devenv page (uv and the virtualenv through devenv's Python options stay there), the `tdd` skill or the `ferro` skill. The page points to them where needed.
- [ ] The skill's router lists the page with its triggers (`*.py`, `pyproject.toml`), and the skill's description gains one trigger for Python.
- [ ] The Notes list the sources read, with links.
- [ ] `skills-gt` and `pi-bundle` pass.
