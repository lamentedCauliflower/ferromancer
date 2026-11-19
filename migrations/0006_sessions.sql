-- Web logins through Gitea. A row without a login is a sign-in in progress: it holds the PKCE verifier until Gitea calls back.
create table sessions (
    id text primary key,
    verifier text,
    login text,
    created_at timestamptz not null default now()
);
