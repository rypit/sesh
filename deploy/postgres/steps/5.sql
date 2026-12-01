-- Schema 5 (specs/023, ADR 0030): a fact's profile mark and the page a
-- grant opens. `gateway.sql`, which `sesh up` runs after the steps, adds
-- the columns (`memories.profile`, `page_grants.page`); this step marks
-- the version, so `sesh up` backs up first and an older gateway image is
-- refused.
SELECT 1;
