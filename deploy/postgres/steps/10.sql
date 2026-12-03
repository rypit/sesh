-- Schema 10 (specs/033, ADR 0039): which sites a person has a login
-- stored for. `gateway.sql`, which `sesh up` runs after the steps,
-- creates `site_logins`; this step marks the version, so `sesh up` backs
-- up first and an older gateway image is refused.
SELECT 1;
