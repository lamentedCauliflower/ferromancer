-- The Run list filters by one of these and pages by id, newest first: each index serves a filter in that order, so a filter that matches few Runs does not scan the table.
create index runs_agent_id on runs (agent, id);
create index runs_state_id on runs (state, id);
create index runs_repo_id on runs (repo, id);
create index runs_trigger_id on runs (trigger, id);
-- The sweep's reads (`scheduler::last_runs`, `scheduler::reworks`): the latest Task Run of each Agent on each item that was not interrupted, and an item's Rework Runs by start time.
create index runs_last on runs (agent, repo, issue, started_at desc) where repo is not null and state <> 'interrupted';
create index runs_reworks on runs (repo, issue, started_at) where trigger = 'rework' and state <> 'interrupted';
