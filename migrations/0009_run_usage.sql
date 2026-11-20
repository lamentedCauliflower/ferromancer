-- Tokens and cost of a Run, summed from its usage events when it ends; null while it runs or when Pi reported none.
alter table runs add column tokens bigint, add column cost double precision;
