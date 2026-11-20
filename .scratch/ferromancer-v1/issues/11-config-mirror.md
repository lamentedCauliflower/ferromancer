# 11: Config Mirror

**What to build:** On every Ferro start, a read-only `config` repository in the org is regenerated from Nix. It holds each Agent's Role, description, prompt, skills, tools and `reportsTo`, plus an `AGENTS.md` index. Agents can read it and file issues to the Operator but cannot change it.

**Blocked by:** 08 (Declare agents and create their Bot accounts)

**Status:** done

- [x] The Config Mirror contains every Agent and no secrets
- [x] A new commit is made only when the rendered content changes
- [x] Agents can read the repository but cannot push to it or open pull requests on it
- [x] Agents can open issues on it
- [x] A VM test asserts content, the idempotent commit, and the permission refusals
- [x] The Config Mirror matches what ticket 46's base prompt (`nix/prompts/base.md`) tells Agents: a read-only repository named `config` in the organisation listing every Agent with its Role and description, where Agents can open issues (change requests assigned to the Operator); if the design differs, the prompt is updated in the same commit (found reviewing ticket 46)

The Config Mirror is the org's private `config` repository, written by `provision::mirror` after the Agents are provisioned, on every start (not on retry sweeps). `nix/guest.nix` renders its files into the backend's config (`mirror`, path to text): `AGENTS.md` (one line per Agent: Role and description, linking to its file) and `agents/<name>.md` (Role, description, `reportsTo`, skills by name with the Role's defaults, excluded tools, the Agent's own prompt). Only those fields are rendered, so no key, key file or token can reach it. The backend lists the branch's tree, reads back the files that exist, and makes one commit through `POST /contents` (create, update, delete of stray files) as the Operator, and only when something differs; the VM test restores a tampered file in one commit and sees a start with no change make none. Agents cannot push because of a branch protection rule on `**` whose push whitelist is the Operator alone (`rule` in `src/provision.rs`; `protect` keeps it, and stripping collaborators as for any repo), and pull requests are off (`has_pull_requests: false`, which the sweep reads as no pull requests, so the repo is scheduled normally; its issues are assigned to the Operator, so they never start a Run). Agents read it through their Role teams and open issues. `base.md` and the skills (clone `config`, read each Agent's Role and description) already matched, so neither changed. Not covered: Gitea's branch protection does not cover tags, so an Agent could still push a tag to `config`.
