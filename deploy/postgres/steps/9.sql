-- Schema 9 (specs/031, ADR 0037): who changed a memory. `gateway.sql`,
-- which `sesh up` runs after the steps, creates `memory_changes`; this
-- step marks the version, so `sesh up` backs up first and an older
-- gateway image is refused.
SELECT 1;
