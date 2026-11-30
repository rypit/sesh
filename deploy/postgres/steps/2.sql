-- Schema 2 (specs/018, ADR 0025): the audit's 'dropped' outcome, for
-- content the chat relay kept from Open WebUI (by kind and count). Not a
-- refusal of the agent's calls. gateway.sql makes the same constraint.
ALTER TABLE audit DROP CONSTRAINT IF EXISTS audit_outcome_check;
ALTER TABLE audit ADD CONSTRAINT audit_outcome_check
  CHECK (outcome IN ('allowed', 'refused', 'failed', 'attempted', 'dropped'));
