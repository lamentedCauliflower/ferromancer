# 01: Ferromancer merges approved pull requests from a per-repo Merge Queue

**What to build:** Reviewers stop merging. A pull request whose review is complete joins its repository's Merge Queue, and Ferromancer merges each queue's front itself, one pull request at a time per repository. The design is in [ADR 0005](../../../docs/adr/0005-conflicts-resolved-unreviewed-in-the-merge-queue.md), and the terms (Merge Queue, Merger, Resolution, Hand-back) are in the glossary.

How it works today:
- The last reviewer in a series merges with `gt pr merge --match-head-commit`. It knows it is last from its first message (the scheduler's `later` count) and from the ticket's `## Reviewers` list.
- A conflict makes the reviewer request changes. The author's Rework merges the base, then the pull request goes back through review. By then the base has often moved again, so the cycle repeats.

This ticket moves the merge into the sweep. Ticket 04 has the Merger resolve conflicts. Until then, a conflicted front is Escalated.

**Blocked by:** None (can start immediately)

**Status:** done

- [x] Each sweep derives every repository's Merge Queue from Gitea alone (ADR 0004: nothing to store, so nothing to drift). A pull request is in the queue when all of these hold:
  - it is open and not a draft;
  - it is not assigned to the Operator;
  - no review request is open on it;
  - no reviewer's latest review requests changes;
  - its completing approval (the latest approval from the reviewer team that has not been dismissed) was given on its current head commit.

  A push after that approval takes the pull request out of the queue until it is approved again. The queue is ordered by when the completing approval was submitted, oldest first. All of a repository's base branches share one queue.
- [x] The queue is derived by a pure function next to the Runnable evaluator. Unit tests cover each entry condition, the order, and the one-queue-per-repository grouping.
- [x] The sweep merges each queue's front through Gitea's merge, using the Operator's token without `force_merge`, so Gitea still enforces the reviewer approval and the open review requests:
  - it matches the head commit the approval was given on, as the reviewer's merge does now;
  - it deletes the head branch the way a reviewer's merge does now (the repo default, ADR 0002's patch).
- [x] When Gitea refuses the merge:
  - **405 "Please try again later"** (Gitea is re-checking mergeability): the pull request stays at the front for the next sweep.
  - **Conflicts with its base** (`mergeable: false`): it is Escalated with a comment saying so. Ticket 04 replaces this with a Resolution.
  - **Any other refusal:** it is Escalated with a comment that quotes the refusal.

  An Escalated pull request is assigned to the Operator, so it leaves the queue and the next one moves up.
- [x] A repository's next pull request never merges ahead of its front.
- [x] Branch protection on `main`:
  - the reviewer team leaves the merge whitelist, and the Operator stays on it;
  - the approval whitelist stays the reviewer team;
  - a repository protected before this change converges on the next pass.

  A test shows that a reviewer's own merge is refused.
- [x] Prompts and skills say that a reviewer approves or requests changes, and that Ferromancer merges:
  - the `review` skill loses its merge step and its conflict cases (a reviewer judges the diff, not whether it merges);
  - the reviewer prompt drops its merge rules;
  - the base and owner prompts no longer say reviewers merge;
  - the scheduler's review prompt drops "merge the pull request" and "the last reviewer merges", and the `later` count goes if nothing else reads it;
  - the `## Reviewers` lists in the `implement` and `to-tickets` skills say the order reviewers review in, not who merges.

  A grep for "merge" over the prompts and skills finds no Agent told to merge. The `implement` Rework's merge-base step stays for now (ticket 05 rewrites it).
- [x] Docs say that no Agent merges and that the Merge Queue merges for them:
  - ADR 0002's merge whitelist and its reasoning;
  - in `docs/agents.md`, the Roles table and the bullet on who merges;
  - the `ferro` skill, and the README wherever it says reviewers merge.
- [x] Scenario tests (the `testgitea::` tier, beside the review flow's existing tests) and the full-flow check cover:
  - an approval is merged by the sweep;
  - two approved pull requests in one repository merge in approval order;
  - a push after approval keeps a pull request out of the queue until it is approved again;
  - a conflicted front is Escalated, and the next pull request then merges.

## Notes

- Queue derivation: `runnable::merge_queues` and its entry test `queued` (`src/runnable.rs`), pure, beside the evaluator. `scheduler::verdicts` reads a pull request's reviews for it: the completing approval is the latest undismissed `official` approval (the reviewer team's, ticket 79), as (`submitted_at`, `commit_id`), and `rejected` is true when any reviewer's latest undismissed approval or request for changes asks for changes. `Pull` gained `head`, `base`, `approved`, `rejected`; reviews are now read for every open non-draft pull request (they were read only for those with a request or an Agent assignee), the timeline still only for those. Order: approval time, then number; one queue per repository whatever the base. Tests: `the_merge_queue_entry_conditions` (open/draft, Operator-assigned, open review request including a human's, a request for changes, no approval, head moved, approved again), `the_merge_queue_order_and_grouping` (order, ties, two repos, a second base branch, Gitea's listing order), `verdicts_are_the_completing_approval_and_any_standing_request_for_changes`.
- Merge: `scheduler::merge_front`, one front per queue per sweep, as the Operator without `force_merge`, `head_commit_id` = the head the approval was given on, `Do: merge`. The head branch goes with the merge by the repo default (ADR 0002's patch; the scenario `the_review_trigger_...` asserts it). A front a Run holds a Claim on, or that this sweep already Escalated for multiple assignees, waits.
- Refusals. Probed against the real Gitea (28.3): a stale `head_commit_id` is `409 "head out of date"` and the pull request stays; an unapproved merge is `405 "Does not have enough approvals"` (Escalated, quoting Gitea); a conflict AND a re-check are both `405 "Please try again later"`, with `mergeable: false` in the pull request for the conflict. A re-check right after the previous front merged also reads `mergeable: false` for a moment (the base just moved), so reading it once would Escalate good pull requests. Decision: `merge_front` looks up to `LOOKS` (10) times, a second apart; `mergeable` true at any look leaves the pull request at the front for the next sweep, false throughout is a conflict and is Escalated with a comment saying it conflicts with its base. A conflict therefore holds the sweep for ~10 s once (it is Escalated, so it does not recur). The partial work's `git::merge_check` (a git-side conflict check, `mod git;`) was dropped: ticket 03 owns a git module.
- "A repository's next pull request never merges ahead of its front": only `queue[0]` is tried each sweep. Scenarios `the_merge_queue_merges_a_repositorys_approvals_one_at_a_time_in_approval_order` (approved second but opened first merges second, and the other has not merged when the first has) and `a_conflicted_front_is_escalated_and_the_next_pull_request_then_merges` (the next merged at or after the Escalation comment's time; times are whole seconds).
- Branch protection: `provision::main_rule` sends `merge_whitelist_teams: []` and keeps the Operator on the whitelist and the reviewer team on the approvals whitelist; `differs` reads what is sent, so a repository protected before converges. Scenario `a_repo_protected_while_reviewers_merged_converges_to_the_operator_alone`. A reviewer's own merge is refused: the review scenarios' fake reviewer tries one after approving and asserts `merge=405 User not allowed to merge PR` (`the_review_trigger_...`), and the `boot` VM check asserts a reviewer's merge of an approved pull request fails.
- Prompts, skills, docs: as the diff shows (`review`, `reviewer`, base, owner, implementer, `to-tickets`, `implement`'s Reviewers lists, `code-review`, `ferro`, `docs/agents.md`, ADR 0002, `nix/examples/agents/roles.nix`; the README never said reviewers merge). `later` is gone from `Runnable` and the review prompt. The grep for "merge" over `nix/prompts` and `nix/skills` finds only the Ferromancer-merges sentences, the `implement` Rework's merge-base step (ticket 05 rewrites it), and `to-tickets`' "merged code". The `skills-gt` check in `flake.nix` now asserts the reviewer bundle has no `gt pr merge` (it asserted it had one, and `--match-head-commit`).
- Scenarios: `testgitea::` tests that ended in the reviewer's merge now wait for the sweep's merge (`passes_until_merged`), their fake reviewers (`task-run.sh`, `flow-pi.py`) no longer merge, and the flow test expects `pull=#5 approved`. New: the four above plus `a_push_after_approval_keeps_a_pull_request_out_of_the_merge_queue_until_it_is_approved_again` (no merge over four sweeps, no Escalation, merges once approved again). The VM checks `boot` and `webhook` were adapted (the reviewer's merge refused, then waiting for the sweep's merge).
- Not done: nothing in the ticket. Known corner: a pull request Gitea refuses with "Please try again later" for a reason other than a conflict, with `mergeable` false throughout (an empty pull request, say), is Escalated as a conflict. Also `boot.py`'s "the owner cannot merge, even approved" is vacuous if the sweep merges that approved pull request first.
- Checks run: unit and scenario tiers green (`cargo test`: 88 passed, 0 failed). Full `nix flake check`: everything green but `boot` and `web`. `boot` failed before reaching this change on a stale assertion (`17|` migrations, there are 18; fixed in `boot.py`) and then passes (`nix build .#checks.x86_64-linux.boot`, with this ticket's `boot.py` edits). `web` fails on its own (`assert timed(q) < 1`, the `/api/runs` timing, line 177) with nothing of this ticket in it; not touched.
