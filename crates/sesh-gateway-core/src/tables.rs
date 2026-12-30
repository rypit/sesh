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
//! - `runs` and `run_entries` (contract §6) hold each run and its record,
//!   under the owner policy; a posted run keeps no result text (a check
//!   constraint), and only housekeeping deletes ended runs.
//! - `operations` (specs/105) holds each change that reaches outside
//!   sesh: whose, which run, which feature and action, a digest of the
//!   call (never its content), its state and the provider's id, under
//!   the owner policy; ended ones go with the runs.
//! - `list_rows` (specs/100) holds a job's listed changes until 30 days
//!   after their list ended, under the owner policy.
//! - `deferred` (contract §10) holds a feature's deferred work by kind and
//!   id, never content, under the owner policy.
//! - `card_grants` (contract §8) holds the grants that open cards: whose,
//!   which card, what it is about, the hash of its secret only, whether
//!   it is a live view's control grant, which grant opened it and, for
//!   an outside link's page, its address (specs/090). The
//!   gateway can't delete one; `card_grants_prune()` removes those
//!   expired a day ago.
//! - `file_refs` (contract §9) holds file references: whose, which agent's,
//!   which feature's key, the file's name, type and size, and which of the
//!   person's stored files it is, if it is one; never bytes.
//! - `index_items` and `index_passages` hold the index. The vector column
//!   names no size (`sesh up` may size it from the setting); a passage
//!   records which model its vector came from.
//! - `notes` holds a feature's notes to a person (`Cx::tell`): its fixed
//!   words, posted by the core into their chat with an agent and then
//!   erased (a check constraint), with the card it carries by id.
//! - `site_logins` says which sites a person has a login stored for, by
//!   the feature whose site-login credential holds it: the host, when it
//!   was saved and by whom. Never a login: the secret store keeps it under
//!   a digest, so it can't say what it holds.
//! - `confirmations` holds each question a service asked a person of an
//!   agent's call (`core/confirm.rs`): the call, the service's message
//!   made plain, and its opaque state only while it waits (a check
//!   constraint).
//! - `folder_changes` (specs/119, ADR 0113) holds each change to a
//!   person's folder: whose, which feature's place, a digest of the path
//!   (never the path), the versions it goes from and to, its commit, the
//!   kind of change and where it came from, and its state. A started row
//!   is committed before the disk is touched and settled after; a file's
//!   history is its settled rows. Never a file's text.
//! - `signin_methods`, `signins` and `first_links` (specs/123, ADR 0117)
//!   hold how each person signs in to the chat app: a password's
//!   Argon2id hash or a passkey's public credential, never a password;
//!   each sign-in by the SHA-256 of its token only, with when it began,
//!   was last used and last proven; each first sign-in link by its
//!   token's hash, until it is spent, replaced or 24 hours old. All
//!   under the owner policy; a token is looked up across owners by the
//!   core's sweep only.
//! - `chat_runs` (specs/123) says which run a message of a chat came
//!   from, by the chat's id and the message's number: its cards and
//!   files are that run's. Never a word of the chat.
//! - `sent_files` (specs/123) lists the files a person sent in the chat
//!   app or a run handed them: each one's id, name, type and size, its
//!   bytes on the gateway's volume beside the features' own (`core/sent.rs`).
//! - `chat_files` (specs/123) says which sent files came with a person's
//!   message, by the chat's id and the message's number.
//! - `sessions` (specs/126, ADR 0119) holds each use of an agent's
//!   session by one run (`core/sessions/life.rs`, the only module that
//!   reads or writes it): whose, which feature's, the run and chat,
//!   whether it is live or ended, and once ended when, why, the site it
//!   was on, the address to start it again from and whether its last
//!   picture is kept (the picture itself is on the gateway's volume).
//!   The address is never shown, logged, audited or given to an agent.
//! - `notify_prefs` holds each person's notification settings (quiet
//!   hours, the daily limit for results, results on or off), today's
//!   count and what waits for their quiet hours to end: kinds, never
//!   content.

use super::declare::{Rights, Schema, SchemaStep};

/// The core's tables that hold an `owner` column but are not under the
/// owner policy: only the audit log, which the gateway can't read.
pub const NOT_OWNER_SCOPED: &[&str] = &["audit"];

pub static SCHEMA: Schema = Schema {
    steps: &[SchemaStep { n: 1, sql: SQL }],
    owner_tables: &[
        "asks",
        "standing_rules",
        "runs",
        "run_entries",
        "run_calls",
        "operations",
        "list_rows",
        "deferred",
        "card_grants",
        "file_refs",
        "index_items",
        "index_passages",
        "notes",
        "notify_prefs",
        "site_logins",
        "confirmations",
        "folder_changes",
        "signin_methods",
        "signins",
        "first_links",
        "chat_runs",
        "sent_files",
        "chat_files",
        "whereabouts",
        "sessions",
    ],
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
        Rights::all("TABLE runs"),
        Rights::all("TABLE run_entries"),
        Rights::all("TABLE run_calls"),
        Rights::all("TABLE operations"),
        Rights::all("TABLE list_rows"),
        Rights::all("TABLE deferred"),
        Rights {
            on: "TABLE card_grants",
            // A live view's grant moves on with each use.
            rights: "SELECT, INSERT, UPDATE (used_at, expires_at)",
        },
        Rights {
            on: "FUNCTION card_grants_prune()",
            rights: "EXECUTE",
        },
        Rights {
            on: "TABLE file_refs",
            rights: "SELECT, INSERT, DELETE",
        },
        Rights::all("TABLE index_items"),
        Rights::all("TABLE index_passages"),
        Rights::all("TABLE notes"),
        Rights {
            on: "TABLE notify_prefs",
            rights: "SELECT, INSERT, UPDATE",
        },
        Rights::all("TABLE site_logins"),
        Rights::all("TABLE confirmations"),
        Rights::all("TABLE folder_changes"),
        Rights::all("TABLE signin_methods"),
        Rights::all("TABLE signins"),
        Rights::all("TABLE first_links"),
        Rights::all("TABLE chat_runs"),
        Rights::all("TABLE sent_files"),
        Rights::all("TABLE chat_files"),
        Rights::all("TABLE whereabouts"),
        Rights {
            on: "TABLE sessions",
            // What a session is (its owner, agent, feature, run, chat
            // and start) never changes.
            rights: "SELECT, INSERT, UPDATE (state, why, persons, ended_at, site, address, \
                     picture), DELETE",
        },
    ],
};

/// What fills the zone beside every kept time (specs/124 research R2,
/// ADR 0118): `sesh_enter` sets `sesh.owner` and `sesh.zone` (the owner's
/// zone from `whereabouts`, UTC with none) at the start of an owner's
/// transaction; `sesh_times_zone()`, the trigger on every table with a
/// `_zone` column, writes the zone of each time a statement sets and
/// leaves without one, with the offset this database's tz data gives for
/// that moment, and clears it when the time is cleared. With no owner the
/// zone is UTC. A test database defines these too
/// ([`crate::testing`]).
pub const ZONES_SQL: &str = zones_sql!();

macro_rules! zones_sql {
    () => {
        r#"
CREATE OR REPLACE FUNCTION sesh_zone_of(t timestamptz, z text) RETURNS text
  LANGUAGE sql STABLE AS $$
  SELECT CASE WHEN o.s < 0 THEN '-' ELSE '+' END
      || lpad((abs(o.s) / 3600)::text, 2, '0') || ':'
      || lpad(((abs(o.s) % 3600) / 60)::text, 2, '0') || '[' || z || ']'
  FROM (SELECT extract(epoch FROM (t AT TIME ZONE z) - (t AT TIME ZONE 'UTC'))::int AS s) o
$$;

CREATE OR REPLACE FUNCTION sesh_enter(who text) RETURNS text
  LANGUAGE plpgsql AS $$
DECLARE z text;
BEGIN
  PERFORM set_config('sesh.owner', who, true);
  IF to_regclass('whereabouts') IS NOT NULL THEN
    EXECUTE 'SELECT zone FROM whereabouts WHERE owner = $1' INTO z USING who;
  END IF;
  z := COALESCE(z, 'UTC');
  PERFORM set_config('sesh.zone', z, true);
  RETURN z;
END $$;

CREATE OR REPLACE FUNCTION sesh_times_zone() RETURNS trigger
  LANGUAGE plpgsql AS $$
DECLARE
  n jsonb := to_jsonb(NEW);
  o jsonb := CASE WHEN TG_OP = 'UPDATE' THEN to_jsonb(OLD) ELSE '{}'::jsonb END;
  z text := COALESCE(NULLIF(current_setting('sesh.zone', true), ''), 'UTC');
  patch jsonb := '{}'::jsonb;
  k text;
  base text;
  v jsonb;
  t timestamptz;
BEGIN
  FOR k IN SELECT jsonb_object_keys(n) LOOP
    CONTINUE WHEN right(k, 5) <> '_zone' OR length(k) < 6;
    base := left(k, -5);
    CONTINUE WHEN NOT n ? base;
    v := n -> base;
    IF TG_OP = 'UPDATE' THEN
      CONTINUE WHEN v IS NOT DISTINCT FROM o -> base;
      CONTINUE WHEN (n -> k) IS DISTINCT FROM (o -> k);
    ELSE
      CONTINUE WHEN jsonb_typeof(n -> k) = 'string';
    END IF;
    IF jsonb_typeof(v) = 'null' THEN
      patch := patch || jsonb_build_object(k, NULL);
      CONTINUE;
    END IF;
    t := CASE WHEN jsonb_typeof(v) = 'number'
              THEN to_timestamp((v #>> '{}')::double precision)
              ELSE (v #>> '{}')::timestamptz END;
    patch := patch || jsonb_build_object(k, sesh_zone_of(t, z));
  END LOOP;
  IF patch <> '{}'::jsonb THEN
    NEW := jsonb_populate_record(NEW, patch);
  END IF;
  RETURN NEW;
END $$;
"#
    };
}
use zones_sql;

const SQL: &str = concat!(
    zones_sql!(),
    r#"
CREATE TABLE audit (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  at           timestamptz NOT NULL DEFAULT now(),
  at_zone text,
  actor        text NOT NULL CHECK (actor IN ('agent', 'person', 'operator', 'core')),
  agent        uuid,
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
  agent         uuid NOT NULL,
  run           bigint NOT NULL,
  feature       text NOT NULL,
  action        text NOT NULL,
  identity      text NOT NULL,
  created_at    bigint NOT NULL,
  created_at_zone text,
  expires_at    bigint NOT NULL,
  expires_at_zone text,
  state         text NOT NULL CHECK (state IN ('pending', 'running', 'done', 'denied', 'expired')),
  reason        text,
  decided_at    bigint,
  decided_at_zone text,
  args          jsonb,
  outcome       text CHECK (outcome IS NULL OR outcome IN ('done', 'refused', 'failed', 'unknown', 'waiting')),
  result        jsonb,
  hold_until    bigint,
  hold_until_zone text,
  delivered_at  bigint,
  delivered_at_zone text,
  -- What the person chose with their yes (an ask's choices): never content.
  chosen        jsonb,
  -- A mark of what the ask was about when it was made (`cx.see`): a
  -- version, never content. The stored call's handler is given it.
  seen          text
);
CREATE INDEX asks_identity ON asks (agent, identity, seq);
-- One pending ask a call: an identical call made at the same moment holds
-- on the first (threat model F29).
CREATE UNIQUE INDEX asks_one_pending ON asks (owner, agent, identity) WHERE state = 'pending';
REVOKE ALL ON asks FROM PUBLIC;

CREATE TABLE standing_rules (
  id              text PRIMARY KEY,
  version         bigint GENERATED ALWAYS AS IDENTITY,
  owner           text NOT NULL,
  agent           uuid,
  action          text NOT NULL,
  scope           jsonb NOT NULL,
  effect          text NOT NULL CHECK (effect IN ('allow', 'deny')),
  expires_at      bigint,
  expires_at_zone text,
  created_at      bigint NOT NULL,
  created_at_zone text,
  created_by      text NOT NULL CHECK (created_by IN ('person', 'operator')),
  revoked_at      bigint,
  revoked_at_zone text,
  last_matched_at bigint,
  last_matched_at_zone text
);
REVOKE ALL ON standing_rules FROM PUBLIC;

CREATE TABLE runs (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner       text NOT NULL,
  agent       uuid NOT NULL,
  -- A person's message, a feature's source, or the person's answer to
  -- an ask a run ended waiting on.
  started_by  text NOT NULL CHECK (started_by IN ('chat', 'source', 'answer')),
  -- The chat's id, or the feature's own id for what the run is about.
  source      text NOT NULL,
  -- The feature whose source made it due: the run's kind (specs/113,
  -- ADR 0108). Null for a chat's run; an answer's run has what the run
  -- it follows had.
  feature     text,
  chat        text,
  ask         text,
  follows     bigint,
  state       text NOT NULL CHECK (state IN ('queued', 'running', 'ended')),
  end_state   text CHECK (end_state IN ('finished', 'waiting', 'limit', 'made_way', 'failed', 'cancelled')),
  waiting_on  text,
  why         text,
  queued_at   bigint NOT NULL,
  queued_at_zone text,
  started_at  bigint,
  started_at_zone text,
  ended_at    bigint,
  ended_at_zone text,
  post        boolean NOT NULL DEFAULT false,
  result      text,
  posted_at   bigint,
  posted_at_zone text,
  posted_chat text,
  -- The person let its result notify them in quiet hours (a schedule's
  -- own choice): never content.
  rings       boolean NOT NULL DEFAULT false,
  effects     jsonb NOT NULL DEFAULT '[]'::jsonb,
  -- The work that took this run's work over (specs/093 FR-034), by the
  -- id its feature gave it: the run's record counts as that work's from
  -- then on. Never content.
  taken_by    text,
  CHECK ((state = 'ended') = (end_state IS NOT NULL)),
  CHECK (posted_at IS NULL OR result IS NULL),
  CHECK (started_by = 'answer' OR (ask IS NULL AND follows IS NULL)),
  CHECK (started_by <> 'chat' OR feature IS NULL),
  CHECK (started_by <> 'source' OR feature IS NOT NULL)
);
CREATE INDEX runs_agent_state ON runs (agent, state);
CREATE INDEX runs_source ON runs (feature, source, id);
CREATE UNIQUE INDEX runs_one_follow_up ON runs (follows) WHERE follows IS NOT NULL;
REVOKE ALL ON runs FROM PUBLIC;

CREATE TABLE run_entries (
  id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner    text NOT NULL,
  run      bigint NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
  at       bigint NOT NULL,
  at_zone text,
  feature  text NOT NULL,
  action   text NOT NULL,
  does     text NOT NULL CHECK (does IN ('read', 'change')),
  outcome  text NOT NULL CHECK (outcome IN
    ('done', 'refused', 'failed', 'asked', 'repeated', 'denied', 'expired', 'unknown')),
  confirms boolean NOT NULL DEFAULT false,
  digest   text,
  summary  text CHECK (summary IS NULL OR char_length(summary) <= 500),
  ask      text,
  made     text CHECK (made IS NULL OR char_length(made) <= 200)
);
CREATE INDEX run_entries_run ON run_entries (run, id);
CREATE INDEX run_entries_ask ON run_entries (ask) WHERE ask IS NOT NULL;
REVOKE ALL ON run_entries FROM PUBLIC;

-- What the gate saw of each call an agent made (specs/093, ADR 0089
-- d1, d2): its label, and hashes of the call and of its result, so a
-- repeat and a sitting's count are read from here and a restart loses
-- neither. `label` is null while the call is being made. `held` is the
-- first part of the result and `args` the first part of the arguments,
-- kept only where a job may need them (FR-034).
CREATE TABLE run_calls (
  id      bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner   text NOT NULL,
  run     bigint NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
  at      bigint NOT NULL,
  at_zone text,
  feature text NOT NULL,
  action  text NOT NULL,
  reads   boolean NOT NULL,
  counts  boolean NOT NULL,
  call    text NOT NULL,
  label   text CHECK (label IN
    ('failed', 'empty', 'cut', 'repeat', 'asked', 'none', 'closed')),
  result  text,
  shut    boolean NOT NULL DEFAULT false,
  held    text CHECK (held IS NULL OR char_length(held) <= 600),
  args    text CHECK (args IS NULL OR char_length(args) <= 300)
);
CREATE INDEX run_calls_run ON run_calls (run, id);
REVOKE ALL ON run_calls FROM PUBLIC;

-- Each change that reaches outside sesh (specs/105, ADR 0101): written
-- and committed before the change runs, then settled. A digest of the
-- call, never its content; the provider's id of what it made, bounded.
-- `told`: the agent heard of an unknown outcome.
CREATE TABLE operations (
  id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner      text NOT NULL,
  agent      uuid,
  run        bigint,
  feature    text NOT NULL,
  action     text NOT NULL,
  digest     text NOT NULL CHECK (char_length(digest) <= 128),
  state      text NOT NULL CHECK (state IN ('started', 'done', 'failed', 'unknown')),
  made       text CHECK (made IS NULL OR char_length(made) <= 200),
  told       boolean NOT NULL DEFAULT false,
  started_at bigint NOT NULL,
  started_at_zone text,
  ended_at   bigint,
  ended_at_zone text
);
CREATE INDEX operations_unknown ON operations (owner, feature, action, digest)
  WHERE state = 'unknown';
CREATE INDEX operations_started ON operations (state) WHERE state = 'started';
REVOKE ALL ON operations FROM PUBLIC;

-- A job's list (specs/100, ADR 0098): the changes a `do` step listed
-- instead of making them, one row a change; the person approves them on
-- one card. `ask` is the list's ask once its run ended; `before` what
-- the change was about then. A declined or expired list keeps no
-- arguments; rows are deleted 30 days after their list ended.
CREATE TABLE list_rows (
  id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner    text NOT NULL,
  run      bigint NOT NULL REFERENCES runs (id) ON DELETE CASCADE,
  job      text NOT NULL,
  ask      text,
  place    integer NOT NULL,
  feature  text NOT NULL,
  action   text NOT NULL,
  args     jsonb,
  digest   text NOT NULL,
  before   jsonb,
  state    text NOT NULL CHECK (state IN
    ('listed', 'made', 'skipped', 'failed', 'refused', 'unticked', 'declined', 'expired')),
  at       bigint NOT NULL,
  at_zone text,
  ended_at bigint,
  ended_at_zone text,
  UNIQUE (run, digest)
);
CREATE INDEX list_rows_ask ON list_rows (ask, place);
CREATE INDEX list_rows_job ON list_rows (job, digest) WHERE state = 'made';
REVOKE ALL ON list_rows FROM PUBLIC;

CREATE TABLE deferred (
  id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner    text NOT NULL,
  feature  text NOT NULL,
  kind     text NOT NULL,
  item     text NOT NULL CHECK (item ~ '^[A-Za-z0-9_.:-]{1,128}$'),
  added_at bigint NOT NULL,
  added_at_zone text,
  tries    int NOT NULL DEFAULT 0,
  next_at  bigint NOT NULL,
  next_at_zone text,
  state    text NOT NULL CHECK (state IN ('waiting', 'running', 'stuck')),
  -- When it was last marked running: past its lease it is due again
  -- (specs/102 FR-005).
  claimed_at bigint,
  claimed_at_zone text,
  UNIQUE (owner, feature, kind, item)
);
CREATE INDEX deferred_due ON deferred (feature, kind, state, next_at);
REVOKE ALL ON deferred FROM PUBLIC;

CREATE TABLE card_grants (
  id            text PRIMARY KEY,
  owner         text NOT NULL,
  feature       text NOT NULL,
  card          text NOT NULL,
  about         text CHECK (about IS NULL OR about ~ '^[A-Za-z0-9_.:/-]{1,255}$'),
  agent         uuid,
  secret_sha256 text NOT NULL,
  created_at    bigint NOT NULL,
  created_at_zone text,
  expires_at    bigint NOT NULL,
  expires_at_zone text,
  one_use       boolean NOT NULL DEFAULT false,
  used_at       bigint,
  used_at_zone text,
  -- A live view's larger window: the one grant that takes over (ADR 0077).
  control       boolean NOT NULL DEFAULT false,
  -- The grant whose button opened this card, if one did.
  opened_by     text CHECK (opened_by IS NULL OR opened_by ~ '^[0-9a-f]{32}$'),
  -- An outside link's address, on its page only (specs/090).
  link          text CHECK (link IS NULL OR (feature = 'core' AND card = 'link'
                  AND length(link) BETWEEN 1 AND 8192))
);
CREATE INDEX card_grants_expires ON card_grants (expires_at);
CREATE INDEX card_grants_opened_by ON card_grants (opened_by) WHERE opened_by IS NOT NULL;
REVOKE ALL ON card_grants FROM PUBLIC;

-- The gateway may not delete a grant (L-AUD-014: forms keep no DELETE);
-- this removes those expired a day ago, by the database's clock.
CREATE FUNCTION card_grants_prune() RETURNS bigint
  LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public AS $$
DECLARE
  n bigint;
BEGIN
  DELETE FROM public.card_grants
    WHERE expires_at < extract(epoch FROM now())::bigint - 86400;
  GET DIAGNOSTICS n = ROW_COUNT;
  RETURN n;
END
$$;
REVOKE ALL ON FUNCTION card_grants_prune() FROM PUBLIC;

CREATE TABLE file_refs (
  id         text PRIMARY KEY,
  owner      text NOT NULL,
  agent      uuid NOT NULL,
  feature    text NOT NULL,
  key        text NOT NULL,
  name       text NOT NULL,
  mime       text NOT NULL,
  size       bigint NOT NULL CHECK (size >= 0),
  -- The file the person sent that it is (its id in `sent_files`, kept
  -- by the core), if it is one: what an attachment shows.
  stored     text CHECK (stored ~ '^[0-9a-f-]{36}$'),
  created_at bigint NOT NULL,
  created_at_zone text,
  expires_at bigint NOT NULL,
  expires_at_zone text
);
CREATE INDEX file_refs_expires ON file_refs (expires_at);
REVOKE ALL ON file_refs FROM PUBLIC;

CREATE EXTENSION IF NOT EXISTS vector;
CREATE TABLE index_items (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner       text NOT NULL,
  kind        text NOT NULL,
  ref         text NOT NULL CHECK (char_length(ref) BETWEEN 1 AND 200),
  title       text NOT NULL DEFAULT '' CHECK (char_length(title) <= 500),
  fields      jsonb NOT NULL DEFAULT '{}',
  cut         boolean NOT NULL DEFAULT false,
  expires_at  bigint,
  expires_at_zone text,
  updated_at  bigint NOT NULL,
  updated_at_zone text,
  UNIQUE (owner, kind, ref)
);
CREATE INDEX index_items_expires ON index_items (expires_at) WHERE expires_at IS NOT NULL;
CREATE TABLE index_passages (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  item         bigint NOT NULL REFERENCES index_items (id) ON DELETE CASCADE,
  owner        text NOT NULL,
  kind         text NOT NULL,
  seq          int NOT NULL,
  starts       int NOT NULL,
  ends         int NOT NULL,
  text         text NOT NULL,
  tsv          tsvector GENERATED ALWAYS AS (to_tsvector('simple', text)) STORED,
  embedding    vector,
  embed_model  text,
  stale        boolean NOT NULL DEFAULT false,
  UNIQUE (item, seq)
);
CREATE INDEX index_passages_tsv ON index_passages USING gin (tsv);
CREATE INDEX index_passages_owner_kind ON index_passages (owner, kind);
REVOKE ALL ON index_items, index_passages FROM PUBLIC;

CREATE TABLE notes (
  id        bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner     text NOT NULL,
  agent     uuid NOT NULL,
  feature   text NOT NULL,
  chat      text CHECK (chat IS NULL OR char_length(chat) BETWEEN 1 AND 64),
  text      text CHECK (text IS NULL OR char_length(text) <= 2000),
  card      text CHECK (card IS NULL OR card ~ '^[A-Za-z0-9_.:/-]{1,255}$'),
  notify    boolean NOT NULL DEFAULT false,
  made_at   bigint NOT NULL,
  made_at_zone text,
  posted_at bigint,
  posted_at_zone text,
  CHECK (posted_at IS NULL OR text IS NULL)
);
CREATE INDEX notes_waiting ON notes (id) WHERE posted_at IS NULL;
REVOKE ALL ON notes FROM PUBLIC;

CREATE TABLE notify_prefs (
  owner       text PRIMARY KEY,
  quiet_from  text NOT NULL DEFAULT '' CHECK (quiet_from ~ '^([01][0-9]|2[0-3]):[0-5][0-9]$' OR quiet_from = ''),
  quiet_to    text NOT NULL DEFAULT '' CHECK (quiet_to ~ '^([01][0-9]|2[0-3]):[0-5][0-9]$' OR quiet_to = ''),
  daily_max   int NOT NULL DEFAULT 10 CHECK (daily_max BETWEEN 0 AND 1000),
  results_on  boolean NOT NULL DEFAULT true,
  day         text NOT NULL DEFAULT '',
  -- The zone `day` was counted in (specs/124): the person's then.
  zone        text NOT NULL DEFAULT 'UTC',
  sent_today  int NOT NULL DEFAULT 0,
  held        text[] NOT NULL DEFAULT '{}',
  CHECK ((quiet_from = '') = (quiet_to = ''))
);
REVOKE ALL ON notify_prefs FROM PUBLIC;

CREATE TABLE site_logins (
  owner     text NOT NULL DEFAULT NULLIF(current_setting('sesh.owner', true), ''),
  feature   text NOT NULL,
  host      text NOT NULL CHECK (length(host) BETWEEN 1 AND 253),
  saved_at  bigint NOT NULL,
  saved_at_zone text,
  saved_by  text NOT NULL CHECK (saved_by IN ('person', 'operator')),
  PRIMARY KEY (owner, feature, host)
);
REVOKE ALL ON site_logins FROM PUBLIC;

CREATE TABLE confirmations (
  id          text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
  owner       text NOT NULL,
  agent       uuid NOT NULL,
  run         bigint NOT NULL,
  feature     text NOT NULL,
  action      text NOT NULL,
  args        jsonb NOT NULL,
  reads       boolean NOT NULL,
  tool        text NOT NULL,
  message     text NOT NULL CHECK (char_length(message) <= 2000),
  always      boolean NOT NULL,
  state       text,
  status      text NOT NULL CHECK (status IN ('pending', 'allowed', 'denied', 'expired')),
  outcome     text CHECK (outcome IS NULL OR outcome IN ('done', 'refused', 'failed')),
  created_at  bigint NOT NULL,
  created_at_zone text,
  expires_at  bigint NOT NULL,
  expires_at_zone text,
  answered_at bigint,
  answered_at_zone text,
  -- The service's opaque state is kept only while it waits: for the
  -- person's answer, or, for a read they allowed, for the agent's next
  -- same call, which carries it.
  CHECK (status = 'pending' OR state IS NULL
         OR (status = 'allowed' AND reads AND outcome IS NULL))
);
CREATE INDEX confirmations_waiting ON confirmations (agent, expires_at) WHERE status = 'pending';
CREATE INDEX confirmations_allowed ON confirmations (agent) WHERE status = 'allowed' AND state IS NOT NULL;
REVOKE ALL ON confirmations FROM PUBLIC;

-- A change to a person's folder (specs/119, ADR 0113): written down as
-- started before the disk is touched, settled in the action's
-- transaction after. A path's digest, never the path; versions are git
-- blob ids; never a file's text.
CREATE TABLE folder_changes (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  owner        text NOT NULL,
  feature      text NOT NULL,
  path_digest  text NOT NULL CHECK (path_digest ~ '^[0-9a-f]{32}$'),
  from_version text CHECK (from_version IS NULL OR from_version ~ '^[0-9a-f]{40}$'),
  to_version   text CHECK (to_version IS NULL OR to_version ~ '^[0-9a-f]{40}$'),
  commit       text CHECK (commit IS NULL OR commit ~ '^[0-9a-f]{40}$'),
  kind         text NOT NULL CHECK (kind IN
    ('made', 'changed', 'put_back', 'forgot', 'moved', 'removed', 'logged')),
  origin       text NOT NULL CHECK (origin IN
    ('person', 'chat', 'run', 'operator', 'core', 'outside')),
  source       text CHECK (source IS NULL OR char_length(source) <= 60),
  agent        uuid,
  run          bigint,
  state        text NOT NULL CHECK (state IN ('started', 'settled', 'failed')),
  started_at   bigint NOT NULL,
  started_at_zone text,
  settled_at   bigint,
  settled_at_zone text
);
CREATE INDEX folder_changes_path ON folder_changes (owner, path_digest, id DESC)
  WHERE state = 'settled';
CREATE INDEX folder_changes_started ON folder_changes (owner) WHERE state = 'started';
REVOKE ALL ON folder_changes FROM PUBLIC;

-- What the core posted into a person's chat (specs/122): the digest of
-- its text, never the text.
CREATE TABLE signin_methods (
  id        text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
  owner     text NOT NULL,
  kind      text NOT NULL CHECK (kind IN ('password', 'passkey')),
  hash      text CHECK (hash IS NULL OR hash LIKE '$argon2id$%'),
  credential jsonb,
  cred_id   text CHECK (cred_id IS NULL OR (cred_id ~ '^[A-Za-z0-9_-]+$' AND char_length(cred_id) BETWEEN 16 AND 1400)),
  device    text NOT NULL DEFAULT '' CHECK (char_length(device) <= 60),
  added_at  bigint NOT NULL,
  added_at_zone text,
  used_at   bigint,
  used_at_zone text,
  CHECK ((kind = 'password') = (hash IS NOT NULL)),
  CHECK ((kind = 'passkey') = (credential IS NOT NULL AND cred_id IS NOT NULL))
);
CREATE UNIQUE INDEX signin_methods_one_password ON signin_methods (owner) WHERE kind = 'password';
CREATE UNIQUE INDEX signin_methods_passkey ON signin_methods (cred_id) WHERE cred_id IS NOT NULL;
REVOKE ALL ON signin_methods FROM PUBLIC;

CREATE TABLE signins (
  token_hash text PRIMARY KEY CHECK (token_hash ~ '^[0-9a-f]{64}$'),
  owner      text NOT NULL,
  device     text NOT NULL DEFAULT '' CHECK (char_length(device) <= 60),
  began_at   bigint NOT NULL,
  began_at_zone text,
  used_at    bigint NOT NULL,
  used_at_zone text,
  checked_at bigint NOT NULL,
  checked_at_zone text,
  ended_at   bigint,
  ended_at_zone text
);
CREATE INDEX signins_owner ON signins (owner) WHERE ended_at IS NULL;
REVOKE ALL ON signins FROM PUBLIC;

CREATE TABLE first_links (
  token_hash text PRIMARY KEY CHECK (token_hash ~ '^[0-9a-f]{64}$'),
  owner      text NOT NULL,
  made_at    bigint NOT NULL,
  made_at_zone text,
  ends_at    bigint NOT NULL,
  ends_at_zone text,
  spent_at   bigint,
  spent_at_zone text,
  CHECK (ends_at = made_at + 86400)
);
REVOKE ALL ON first_links FROM PUBLIC;

CREATE TABLE chat_runs (
  owner text NOT NULL,
  chat  text NOT NULL CHECK (chat ~ '^[A-Za-z0-9-]{1,64}$'),
  n     integer NOT NULL CHECK (n >= 1),
  run   bigint NOT NULL,
  PRIMARY KEY (owner, chat, n)
);
REVOKE ALL ON chat_runs FROM PUBLIC;

CREATE TABLE sent_files (
  owner    text NOT NULL,
  id       text NOT NULL CHECK (id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'),
  name     text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 255),
  mime     text NOT NULL CHECK (char_length(mime) BETWEEN 1 AND 100),
  size     bigint NOT NULL CHECK (size >= 0),
  added_at bigint NOT NULL,
  added_at_zone text,
  PRIMARY KEY (owner, id)
);
REVOKE ALL ON sent_files FROM PUBLIC;

CREATE TABLE chat_files (
  owner text NOT NULL,
  chat  text NOT NULL CHECK (chat ~ '^[A-Za-z0-9-]{1,64}$'),
  n     integer NOT NULL CHECK (n >= 1),
  file  text NOT NULL CHECK (file ~ '^[0-9a-f-]{36}$'),
  PRIMARY KEY (owner, chat, n, file)
);
REVOKE ALL ON chat_files FROM PUBLIC;

CREATE TABLE whereabouts (
  owner          text PRIMARY KEY,
  -- The person's zone: an IANA name both the gateway and this database
  -- know; null until one is given (UTC is used).
  zone           text,
  zone_from      text CHECK (zone_from IN ('page', 'operator')),
  zone_set       bigint,
  zone_set_zone  text,
  -- Their last known location, on by default; one point, no history.
  location_on    boolean NOT NULL DEFAULT true,
  lat            double precision CHECK (lat BETWEEN -90 AND 90),
  lon            double precision CHECK (lon BETWEEN -180 AND 180),
  accuracy_m     integer CHECK (accuracy_m >= 0),
  town           text CHECK (char_length(town) <= 200),
  town_lat       double precision,
  town_lon       double precision,
  taken          bigint,
  taken_zone     text,
  CHECK ((zone IS NULL) = (zone_from IS NULL)),
  CHECK ((lat IS NULL) = (lon IS NULL) AND (lat IS NULL) = (taken IS NULL)),
  CHECK (location_on OR (lat IS NULL AND town IS NULL AND accuracy_m IS NULL))
);
REVOKE ALL ON whereabouts FROM PUBLIC;

CREATE TABLE sessions (
  id         text PRIMARY KEY CHECK (id ~ '^[0-9a-f]{32}$'),
  owner      text NOT NULL,
  agent      uuid NOT NULL,
  feature    text NOT NULL CHECK (char_length(feature) BETWEEN 1 AND 64),
  -- The run that started it, and that run's chat if it has one. No
  -- foreign key: the row goes with its run only after its picture.
  run        bigint NOT NULL,
  chat       text CHECK (chat IS NULL OR char_length(chat) <= 64),
  state      text NOT NULL CHECK (state IN ('live', 'ended')),
  why        text CHECK (why IN ('finished', 'stopped', 'unwatched', 'restarted', 'lost')),
  -- Live because the person started it again: no run holds it.
  persons    boolean NOT NULL DEFAULT false,
  started_at bigint NOT NULL,
  started_at_zone text,
  ended_at   bigint,
  ended_at_zone text,
  -- Where it was when it ended: the host, and the address to start it
  -- again from (never shown, logged, audited or given to an agent).
  site       text CHECK (site IS NULL OR char_length(site) BETWEEN 1 AND 253),
  address    text CHECK (address IS NULL OR (char_length(address) BETWEEN 1 AND 2048
                                             AND address ~ '^https?:')),
  -- Whether its last picture is kept, on the gateway's volume.
  picture    boolean NOT NULL DEFAULT false,
  CHECK ((state = 'live') = (why IS NULL)),
  CHECK ((state = 'live') = (ended_at IS NULL))
);
CREATE INDEX sessions_by_run ON sessions (owner, run);
CREATE INDEX sessions_by_chat ON sessions (owner, chat) WHERE chat IS NOT NULL;
CREATE INDEX sessions_pictures ON sessions (owner, ended_at) WHERE picture;
REVOKE ALL ON sessions FROM PUBLIC;

CREATE TRIGGER sesh_zone BEFORE INSERT OR UPDATE ON audit
  FOR EACH ROW EXECUTE FUNCTION sesh_times_zone();
"#
);
