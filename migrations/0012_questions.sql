-- A question a Chat Run's Pi has raised through ask_operator (ticket 55): Pi's extension UI request, until the Operator answers it.
create table questions (
    run bigint not null references runs (id),
    id text not null, -- Pi's request id, unique within the Run
    kind text not null check (kind in ('choice', 'text', 'confirm')),
    title text not null,
    options text[] not null default '{}',
    -- What the Operator answered, as the JSON Pi's response carries it: {"value": ...}, {"confirmed": ...} or {"cancelled": true}; null while pending.
    answer text,
    asked_at timestamptz not null default now(),
    primary key (run, id)
);
