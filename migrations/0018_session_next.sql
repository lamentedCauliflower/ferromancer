-- Where a sign-in returns to (`/auth/login?next=`), held on the pending row until Gitea calls back.
alter table sessions add column next text;
