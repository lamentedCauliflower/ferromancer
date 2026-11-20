-- A Conversation is the persistent chat thread with one chatable Agent. Its Pi session file is
-- /state/ferromancer/conversations/<id>/session.jsonl, so the path is derived, not stored.
create table conversations (
    id bigserial primary key,
    agent text not null,
    created_at timestamptz not null default now()
);
-- The Conversation a Chat Run serves; null for Task Runs and Runs started by hand.
alter table runs add column conversation bigint references conversations (id);
