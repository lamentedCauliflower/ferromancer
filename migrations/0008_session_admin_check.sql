-- When Gitea was last asked whether the session's user is still an admin.
alter table sessions add column checked_at timestamptz not null default now();
