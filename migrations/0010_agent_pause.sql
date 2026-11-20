-- Set by the daily cost cap to the next UTC midnight: the evaluator skips the Agent while this is in the future, so the pause
-- lifts by itself. The Operator's unpause (ticket 44) sets it to null.
alter table agents_state add column paused_until timestamptz;
