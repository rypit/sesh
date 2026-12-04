//! The core's own tables (specs/037 contract §5; ADR 0043 d25, d30): the
//! audit log, the asks an agent's changes wait on, and the person's
//! standing rules. One fresh definition, applied as a feature's schema
//! is: `sesh-gateway schema` prints it under `core`.
//!
//! - `audit` has no owner policy: the gateway's role may only insert into
//!   it and run `audit_prune`, which keeps at least 30 days.
//! - `asks` and `standing_rules` are under the owner policy. The gateway
//!   may never delete either; a rule's only changes are its revocation
//!   and when it last matched (column grants).

use super::declare::{Rights, Schema, SchemaStep};

/// The core's tables that hold an `owner` column but are not under the
/// owner policy: only the audit log, which the gateway can't read.
pub const NOT_OWNER_SCOPED: &[&str] = &["audit"];

pub static SCHEMA: Schema = Schema {
    steps: &[SchemaStep { n: 1, sql: SQL }],
    owner_tables: &["asks", "standing_rules"],
    grants: &[
        Rights {
            on: "TABLE audit",
            rights: "INSERT",
        },
        Rights {
            on: "FUNCTION audit_prune(int)",
            rights: "EXECUTE",
        },
        Rights {
            on: "TABLE asks",
            rights: "SELECT, INSERT, UPDATE",
        },
        Rights {
            on: "TABLE standing_rules",
            rights: "SELECT, INSERT, UPDATE (revoked_at, last_matched_at)",
        },
    ],
};

const SQL: &str = r#"
CREATE TABLE audit (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  at           timestamptz NOT NULL DEFAULT now(),
  actor        text NOT NULL CHECK (actor IN ('agent', 'person', 'operator', 'core')),
  agent        text,
  owner        text,
  run          bigint,
  feature      text,
  action       text,
  args_summary jsonb NOT NULL DEFAULT '{}'::jsonb,
  outcome      text NOT NULL CHECK (outcome IN
    ('allowed', 'attempted', 'failed', 'refused', 'asked', 'approved', 'denied', 'delivered')),
  reason       text,
  call_id      text
);
CREATE INDEX audit_at ON audit (at);
CREATE INDEX audit_call_id ON audit (call_id) WHERE call_id IS NOT NULL;
REVOKE ALL ON audit FROM PUBLIC;

CREATE FUNCTION audit_prune(keep_days int) RETURNS bigint
  LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public AS $$
DECLARE
  n bigint;
BEGIN
  IF keep_days IS NULL OR keep_days < 30 THEN
    RAISE EXCEPTION 'audit rows are kept at least 30 days';
  END IF;
  DELETE FROM public.audit WHERE id IN (
    SELECT id FROM public.audit
    WHERE at < now() - make_interval(days => keep_days)
    ORDER BY at LIMIT 10000);
  GET DIAGNOSTICS n = ROW_COUNT;
  RETURN n;
END
$$;
REVOKE ALL ON FUNCTION audit_prune(int) FROM PUBLIC;

CREATE TABLE asks (
  id            text PRIMARY KEY,
  seq           bigint GENERATED ALWAYS AS IDENTITY,
  owner         text NOT NULL,
  agent         text NOT NULL,
  run           bigint NOT NULL,
  feature       text NOT NULL,
  action        text NOT NULL,
  identity      text NOT NULL,
  secret_sha256 text NOT NULL,
  created_at    bigint NOT NULL,
  expires_at    bigint NOT NULL,
  state         text NOT NULL CHECK (state IN ('pending', 'running', 'done', 'denied', 'expired')),
  reason        text,
  decided_at    bigint,
  args          jsonb,
  outcome       text CHECK (outcome IS NULL OR outcome IN ('done', 'refused', 'failed', 'unknown')),
  result        jsonb,
  hold_until    bigint,
  delivered_at  bigint
);
CREATE INDEX asks_identity ON asks (agent, identity, seq);
REVOKE ALL ON asks FROM PUBLIC;

CREATE TABLE standing_rules (
  id              text PRIMARY KEY,
  version         bigint GENERATED ALWAYS AS IDENTITY,
  owner           text NOT NULL,
  agent           text,
  action          text NOT NULL,
  scope           jsonb NOT NULL,
  effect          text NOT NULL CHECK (effect IN ('allow', 'deny')),
  expires_at      bigint,
  created_at      bigint NOT NULL,
  created_by      text NOT NULL CHECK (created_by IN ('person', 'operator')),
  revoked_at      bigint,
  last_matched_at bigint
);
REVOKE ALL ON standing_rules FROM PUBLIC;
"#;
