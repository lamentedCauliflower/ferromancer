-- The Conversation list (ticket 54): `title` is its first message, cut short, set once; `updated_at` is when its last message went in,
-- so the list is the most recently used first without reading every session file.
alter table conversations add column title text;
alter table conversations add column updated_at timestamptz not null default now();
