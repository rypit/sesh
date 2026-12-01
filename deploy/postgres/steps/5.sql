-- Schema 5 (specs/023, ADR 0030): long tasks. `gateway.sql`, which
-- `sesh up` runs after the steps, makes the tables (`long_tasks`,
-- `task_steps`); this step marks the version, so `sesh up` backs up first
-- and an older gateway image is refused.
SELECT 1;
