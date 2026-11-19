-- Per-Agent health. Provisioning writes it; an unhealthy Agent is skipped by the evaluator until provisioning succeeds again.
create table agents_state (
    agent text primary key,
    healthy boolean not null,
    reason text
);
