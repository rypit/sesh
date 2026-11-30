-- Schema 3 (specs/020, ADR 0026): audit retention. `gateway.sql`, which
-- `sesh up` runs after the steps, makes `audit_prune()` and the `audit (at)`
-- index; this step marks the version, so `sesh up` backs up first and an
-- older gateway image is refused.
SELECT 1;
