-- The sweep's look for an item's latest Run when it is a Resolution (`scheduler::unsettled`, merge-queue 07), for each pull request whose approval is of an older head: the
-- item's `resolve` Runs only, so that one row is read, not the repo's Runs. Partial, so that it does not compete with `runs_repo_id` for the Run list's repo filter.
create index runs_resolutions on runs (repo, issue, id desc) where trigger = 'resolve';
