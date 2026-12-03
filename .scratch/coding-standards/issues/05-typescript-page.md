# 05: TypeScript page

**What to build:** A TypeScript and JavaScript page in the `coding-standards` skill, at the depth of the Rust page. The Rust page sets the shape:
- the checks to run when a repository documents none;
- project setup and compiler configuration;
- libraries to reach for (a table of need, library and how);
- dependencies, naming and comments, types, errors, async, security and tests;
- a Done checklist.

Each rule leads with its target, and each anti-pattern is named with its replacement. Research the toolchain versions an Agent actually gets (devenv's `languages.javascript` and `languages.typescript` at the pinned nixpkgs), and primary sources only. Check every claim in a scratch project before it goes on the page. Written with the writing-for-agents discipline.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] The page covers every section the Rust page has, with rules specific to TypeScript and JavaScript: exact tools, libraries, compiler options, commands and thresholds, not general advice.
- [ ] Every command, configuration snippet and version claim was run or checked in a scratch project with the Ferro's own toolchain. The Notes record the versions and what was run.
- [ ] Nothing restates the devenv page (installing dependencies through devenv's JavaScript options stays there), the `tdd` skill (test method) or the `ferro` skill (Workspace facts). The page points to them where needed.
- [ ] The skill's router lists the page with its triggers (`*.ts`, `*.tsx`, `*.js`, `package.json`, `tsconfig.json`), and the skill's description gains one trigger for TypeScript.
- [ ] The Notes list the sources read, with links.
- [ ] `skills-gt` and `pi-bundle` pass.
