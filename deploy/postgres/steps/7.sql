-- Schema 7 (specs/027, ADR 0034): the index. `gateway.sql`, which
-- `sesh up` runs after the steps, creates `index_items` and
-- `index_passages`; this step marks the version, so `sesh up` backs up
-- first and an older gateway image is refused.
SELECT 1;
