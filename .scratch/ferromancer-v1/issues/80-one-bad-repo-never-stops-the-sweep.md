# 80: One bad repo never stops the sweep

**What to build:** Each repo's snapshot and protection is isolated, so an error on one repo is logged and skipped, not fatal to the whole sweep. Ticket 53 found that a single empty repo, whose PR listing Gitea answers with 404, made every sweep fail, so no Task Run started anywhere. It patched that one case by skipping PRs on empty repos. The cause is general: `scheduler::snapshot` and `provision::protect` use `?` on every per-repo call, so any one repo's error (a deleted repo mid-sweep, a transient 5xx, an odd state) stops scheduling and protection for all repos. Ticket 68's review noted the same for protection. Found reviewing ticket 53.

**Blocked by:** 53 (Idle timeout and resume in a fresh Workspace)

**Status:** done

- [x] A per-repo error in the snapshot or protection is logged with the repo name and that repo is skipped; other repos are scheduled and protected in the same sweep
- [x] Errors that affect everything (Gitea unreachable, the org listing fails) still fail the sweep as today
- [x] A repo that keeps failing is logged at most once per sweep, without growing noise
- [x] A VM test makes one repo fail its snapshot (e.g. a stand-in returning 500 through a test-only fault, or a repo deleted between listing and reading) and shows an issue in another repo still gets its Run and a new repo still gets protected

A repo that fails is skipped whole, never evaluated from partial data, with one log line naming the repo and the failing URL (so the issue or pull request number) per sweep. The VM test disables pull requests on a repo, so Gitea answers 404 to its `/pulls` listing every time; the protection side uses the same log-and-continue pattern but the VM test doesn't make it fail (no deterministic way found: an archived repo only refuses a rule write after it drifted).
