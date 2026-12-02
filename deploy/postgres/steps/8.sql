-- Schema 8 (specs/028, ADR 0036): a person's files. `gateway.sql`, which
-- `sesh up` runs after the steps, creates `files`; this step marks the
-- version, so `sesh up` backs up first and an older gateway image is
-- refused.
SELECT 1;
