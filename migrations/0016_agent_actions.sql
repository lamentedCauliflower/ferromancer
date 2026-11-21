-- What the Operator did to an Agent, with who and when (ticket 44: unpause). `spent_today` is the Agent's spend that UTC day at that moment:
-- after an unpause the daily cost cap counts only spend above it, so the old spend does not pause the Agent again at once.
create table agent_actions (
    id bigserial primary key,
    agent text not null,
    action text not null,
    actor text not null,
    at timestamptz not null default now(),
    spent_today double precision not null default 0
);
create index agent_actions_agent_id on agent_actions (agent, id);
