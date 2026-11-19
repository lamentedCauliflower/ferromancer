-- One row per Run. Later tickets add what started it, usage and the like.
create table runs (
    id bigserial primary key,
    agent text not null,
    workspace_user text not null,
    state text not null default 'starting'
        check (state in ('starting', 'running', 'succeeded', 'failed', 'timed_out', 'cancelled', 'interrupted')),
    started_at timestamptz not null default now(),
    ended_at timestamptz,
    exit_reason text,
    session_file text
);
