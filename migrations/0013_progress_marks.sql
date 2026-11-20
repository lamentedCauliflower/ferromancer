-- The no-progress rule (ticket 27): when an Agent's Task Run on an item ends with the item still Runnable for it, `seen` is the newest
-- timeline event id the item had then. The item is not Runnable for that Agent again until someone else adds a newer event.
create table progress_marks (
    agent text not null,
    repo text not null,
    issue bigint not null,
    seen bigint not null,
    primary key (agent, repo, issue)
);
