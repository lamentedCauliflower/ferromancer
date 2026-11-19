-- What started a Task Run (issue, later review and rework); null for Runs started by hand.
alter table runs add column trigger text;
