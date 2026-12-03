-- Idempotent migration (specs/002-gateway-core, 006, 007). Run by `sesh up`
-- as the superuser through psql on stdin, before any service starts, after
-- `\set gateway_pw '...'` and one `\set <role>_pw '...'` line per service
-- role; never logged. `sesh up` then appends, for each service database,
-- `\c <database>` and deploy/postgres/owners.sql, which hands everything in
-- it to the database's owner.
\set ON_ERROR_STOP on

-- A login per adopted service, named after it and its database, that owns
-- only that database: never the superuser (specs/007 research.md R1,
-- ADR 0010). Miniflux's came first (specs/006 research.md R2).
DO $$ BEGIN
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'openwebui') THEN
    CREATE ROLE openwebui LOGIN;
  END IF;
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'litellm') THEN
    CREATE ROLE litellm LOGIN;
  END IF;
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'infisical') THEN
    CREATE ROLE infisical LOGIN;
  END IF;
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'paperless') THEN
    CREATE ROLE paperless LOGIN;
  END IF;
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'miniflux') THEN
    CREATE ROLE miniflux LOGIN;
  END IF;
END $$;
ALTER ROLE openwebui LOGIN PASSWORD :'openwebui_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE litellm LOGIN PASSWORD :'litellm_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE infisical LOGIN PASSWORD :'infisical_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE paperless LOGIN PASSWORD :'paperless_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
ALTER ROLE miniflux LOGIN PASSWORD :'miniflux_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;

-- The gateway's audit log (specs/002), owned by the superuser.
SELECT 'CREATE DATABASE gateway' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'gateway') \gexec
-- Each service's database. Open WebUI's and LiteLLM's are also made by
-- init.sql on first boot, as the superuser; they are handed over below.
SELECT 'CREATE DATABASE openwebui OWNER openwebui' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'openwebui') \gexec
SELECT 'CREATE DATABASE litellm OWNER litellm' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'litellm') \gexec
-- Infisical (specs/004 research.md R5).
SELECT 'CREATE DATABASE infisical OWNER infisical' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'infisical') \gexec
-- Paperless-ngx (specs/005 research.md R6).
SELECT 'CREATE DATABASE paperless OWNER paperless' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'paperless') \gexec
-- Miniflux (specs/006 research.md R1).
SELECT 'CREATE DATABASE miniflux OWNER miniflux' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'miniflux') \gexec

-- Databases an earlier version created as the superuser change hands.
ALTER DATABASE openwebui OWNER TO openwebui;
ALTER DATABASE litellm OWNER TO litellm;
ALTER DATABASE infisical OWNER TO infisical;
ALTER DATABASE paperless OWNER TO paperless;
ALTER DATABASE miniflux OWNER TO miniflux;

DO $$ BEGIN
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'sesh_gateway') THEN
    CREATE ROLE sesh_gateway LOGIN;
  END IF;
END $$;
ALTER ROLE sesh_gateway PASSWORD :'gateway_pw';

-- Only a database's own login may connect to it (and the superuser).
REVOKE CONNECT ON DATABASE gateway FROM PUBLIC;
REVOKE CONNECT ON DATABASE openwebui FROM PUBLIC;
REVOKE CONNECT ON DATABASE litellm FROM PUBLIC;
REVOKE CONNECT ON DATABASE infisical FROM PUBLIC;
REVOKE CONNECT ON DATABASE paperless FROM PUBLIC;
REVOKE CONNECT ON DATABASE miniflux FROM PUBLIC;
GRANT CONNECT ON DATABASE gateway TO sesh_gateway;
GRANT CONNECT ON DATABASE openwebui TO openwebui;
GRANT CONNECT ON DATABASE litellm TO litellm;
GRANT CONNECT ON DATABASE infisical TO infisical;
GRANT CONNECT ON DATABASE paperless TO paperless;
GRANT CONNECT ON DATABASE miniflux TO miniflux;
-- The default databases too: a service login reaches only its own.
REVOKE CONNECT ON DATABASE sesh FROM PUBLIC;
REVOKE CONNECT ON DATABASE postgres FROM PUBLIC;

\c gateway

CREATE TABLE IF NOT EXISTS audit (
  id           bigserial PRIMARY KEY,
  at           timestamptz NOT NULL DEFAULT now(),
  agent        text NOT NULL,
  execution    text,
  connector    text,
  method       text,
  args_summary jsonb NOT NULL DEFAULT '{}'::jsonb,
  outcome      text NOT NULL CHECK (outcome IN ('allowed', 'refused', 'failed')),
  reason       text
);
CREATE INDEX IF NOT EXISTS audit_agent_at ON audit (agent, at);
-- specs/013 (ADR 0020): a call that changes something is written as an
-- attempt before it acts and again with its outcome, linked by a call id
-- the gateway makes (it can't read this table back).
-- specs/018 (ADR 0025) adds 'dropped': content the chat relay kept from
-- Open WebUI, by kind and count; not a refusal of the agent's calls.
-- One statement, so re-running this file never narrows the list.
ALTER TABLE audit ADD COLUMN IF NOT EXISTS call_id text;
ALTER TABLE audit DROP CONSTRAINT IF EXISTS audit_outcome_check;
ALTER TABLE audit ADD CONSTRAINT audit_outcome_check
  CHECK (outcome IN ('allowed', 'refused', 'failed', 'attempted', 'dropped'));
CREATE INDEX IF NOT EXISTS audit_call_id ON audit (call_id) WHERE call_id IS NOT NULL;

REVOKE ALL ON audit FROM PUBLIC;
REVOKE ALL ON audit FROM sesh_gateway;
GRANT INSERT ON audit TO sesh_gateway;
GRANT USAGE ON SEQUENCE audit_id_seq TO sesh_gateway;
-- Retention (specs/020 R4, ADR 0026): the gateway still can't read or
-- delete rows; it may only run this function, which deletes rows older
-- than its argument and refuses under 30 days, so recent rows can't go.
-- Batches of 10,000 keep other writes moving; callers loop until 0.
CREATE INDEX IF NOT EXISTS audit_at ON audit (at);
CREATE OR REPLACE FUNCTION audit_prune(keep_days int) RETURNS bigint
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
GRANT EXECUTE ON FUNCTION audit_prune(int) TO sesh_gateway;
REVOKE CREATE ON SCHEMA public FROM PUBLIC;

-- Approvals and one-time credential forms (specs/004 data-model.md). The
-- gateway may insert, read and update them, never delete; only secret
-- hashes are stored.
CREATE TABLE IF NOT EXISTS approvals (
  id            text PRIMARY KEY,
  agent         text NOT NULL,
  connector     text NOT NULL,
  method        text NOT NULL,
  fingerprint   text NOT NULL,
  shown_text    text NOT NULL,
  secret_sha256 text NOT NULL,
  created_at    bigint NOT NULL,
  expires_at    bigint NOT NULL,
  state         text NOT NULL CHECK (state IN ('pending', 'approved', 'denied', 'expired', 'used')),
  reason        text,
  decided_at    bigint,
  used_at       bigint
);
CREATE INDEX IF NOT EXISTS approvals_agent_fp ON approvals (agent, fingerprint, created_at);
-- specs/012 (ADR 0018): the request stores the call it runs on approval,
-- and its outcome, delivered to the agent once. Requests from before 012
-- keep NULLs here and their old states.
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS execution    text;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS args         jsonb;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS fields       jsonb;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS target       jsonb;
-- specs/022 (ADR 0029): the choices only the person makes on a request.
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS choices      jsonb;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS ran_at       bigint;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS outcome      text;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS outcome_text text;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS result       jsonb;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS hold_until   bigint;
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS delivered_at bigint;
ALTER TABLE approvals DROP CONSTRAINT IF EXISTS approvals_state_check;
ALTER TABLE approvals ADD CONSTRAINT approvals_state_check
  CHECK (state IN ('pending', 'running', 'done', 'denied', 'expired', 'approved', 'used'));
ALTER TABLE approvals DROP CONSTRAINT IF EXISTS approvals_outcome_check;
ALTER TABLE approvals ADD CONSTRAINT approvals_outcome_check
  CHECK (outcome IS NULL OR outcome IN ('done', 'refused', 'failed', 'unknown'));

CREATE TABLE IF NOT EXISTS credential_forms (
  id            text PRIMARY KEY,
  connector     text NOT NULL,
  name          text NOT NULL,
  secret_sha256 text NOT NULL,
  created_at    bigint NOT NULL,
  expires_at    bigint NOT NULL,
  used_at       bigint
);

-- The order requests were made in: `created_at` is whole seconds, so two
-- identical requests made in the same second tied, and the lookup could
-- pick the older, already collected one (specs/013, found in CI).
ALTER TABLE approvals ADD COLUMN IF NOT EXISTS seq bigserial;
CREATE INDEX IF NOT EXISTS approvals_agent_fp_seq ON approvals (agent, fingerprint, seq);

REVOKE ALL ON approvals, credential_forms FROM PUBLIC;
REVOKE ALL ON approvals, credential_forms FROM sesh_gateway;
GRANT INSERT, SELECT, UPDATE ON approvals, credential_forms TO sesh_gateway;
GRANT USAGE ON SEQUENCE approvals_seq_seq TO sesh_gateway;

-- Memory (specs/011, ADR 0015): facts agents saved, one owner each, taken
-- from the agent's token. pgvector is in the Postgres image; creating the
-- extension needs the superuser, which runs this migration.
CREATE EXTENSION IF NOT EXISTS vector;
CREATE TABLE IF NOT EXISTS memories (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  owner       text NOT NULL,
  agent       text NOT NULL,
  fact        text NOT NULL CHECK (char_length(fact) BETWEEN 1 AND 500),
  embedding   vector(384),
  tsv         tsvector GENERATED ALWAYS AS (to_tsvector('simple', fact)) STORED,
  created_at  timestamptz NOT NULL DEFAULT now(),
  updated_at  timestamptz NOT NULL DEFAULT now()
);
-- Part of its owner's profile (specs/024, ADR 0031): sent to the model on
-- every turn. The gateway holds the bound on how many.
ALTER TABLE memories ADD COLUMN IF NOT EXISTS profile boolean NOT NULL DEFAULT false;
CREATE INDEX IF NOT EXISTS memories_owner_updated ON memories (owner, updated_at DESC);
CREATE INDEX IF NOT EXISTS memories_profile ON memories (owner) WHERE profile;
CREATE INDEX IF NOT EXISTS memories_tsv ON memories USING gin (tsv);
CREATE INDEX IF NOT EXISTS memories_embedding ON memories USING hnsw (embedding vector_cosine_ops);
REVOKE ALL ON memories FROM PUBLIC;
REVOKE ALL ON memories FROM sesh_gateway;
GRANT SELECT, INSERT, UPDATE, DELETE ON memories TO sesh_gateway;

-- Standing rules (specs/015, ADR 0023): a person's always allow or always
-- deny for one action and scope. Rows are immutable apart from their
-- revocation and when they last matched; no DELETE.
CREATE TABLE IF NOT EXISTS policy_rules (
  id               text PRIMARY KEY,
  owner            text NOT NULL,
  agent            text,
  action           text NOT NULL,
  scope            jsonb NOT NULL,
  effect           text NOT NULL CHECK (effect IN ('allow', 'deny')),
  expires_at       bigint,
  created_at       bigint NOT NULL,
  created_via      text NOT NULL CHECK (created_via IN ('page', 'card', 'cli')),
  created_by       text NOT NULL,
  revoked_at       bigint,
  last_matched_at  bigint,
  version          bigserial NOT NULL UNIQUE
);
CREATE INDEX IF NOT EXISTS policy_rules_owner_action ON policy_rules (owner, action) WHERE revoked_at IS NULL;
REVOKE ALL ON policy_rules FROM PUBLIC;
REVOKE ALL ON policy_rules FROM sesh_gateway;
GRANT INSERT, SELECT, UPDATE ON policy_rules TO sesh_gateway;
GRANT USAGE ON SEQUENCE policy_rules_version_seq TO sesh_gateway;

-- Schedules (specs/022, ADR 0029; data-model.md). A schedule is made only
-- by the gateway running an approved `schedule.propose`; its request,
-- trigger, owner and agent never change. Times are seconds since 1970.
CREATE TABLE IF NOT EXISTS schedules (
  id                text PRIMARY KEY,
  owner             text NOT NULL,
  agent             text NOT NULL,
  name              text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
  request           text NOT NULL CHECK (char_length(request) BETWEEN 1 AND 2000),
  trigger           jsonb NOT NULL,
  ends_at           bigint NOT NULL,
  period_secs       bigint NOT NULL CHECK (period_secs > 0),
  state             text NOT NULL CHECK (state IN ('active', 'paused', 'cancelled', 'ended')),
  paused_why        text NOT NULL DEFAULT ''
                    CHECK (paused_why IN ('', 'person', 'operator', 'failures', 'agent_gone', 'unlinked')),
  chat_id           text NOT NULL DEFAULT '',
  loud              boolean NOT NULL DEFAULT false,
  next_run_at       bigint,
  failures          int NOT NULL DEFAULT 0,
  page_digest       text NOT NULL DEFAULT '',
  approved_request  text NOT NULL UNIQUE,
  created_at        bigint NOT NULL,
  ended_by          text NOT NULL DEFAULT ''
                    CHECK (ended_by IN ('', 'person', 'agent', 'operator', 'date')),
  extend_offered    boolean NOT NULL DEFAULT false
);
CREATE INDEX IF NOT EXISTS schedules_owner ON schedules (owner);
CREATE INDEX IF NOT EXISTS schedules_due ON schedules (next_run_at) WHERE state = 'active';

-- One row per run or check. `result` holds a reply only until it is
-- posted to the person's chat.
CREATE TABLE IF NOT EXISTS tasks (
  id          text PRIMARY KEY,
  schedule    text NOT NULL REFERENCES schedules (id),
  due_at      bigint NOT NULL,
  started_at  bigint,
  ended_at    bigint,
  kind        text NOT NULL CHECK (kind IN ('run', 'check')),
  status      text NOT NULL
              CHECK (status IN ('waiting', 'running', 'done', 'nothing', 'cut_short', 'failed', 'skipped')),
  result      text,
  posted_at   bigint,
  requests    jsonb NOT NULL DEFAULT '[]',
  error       text NOT NULL DEFAULT '' CHECK (char_length(error) <= 120),
  CHECK (posted_at IS NULL OR result IS NULL)
);
CREATE INDEX IF NOT EXISTS tasks_schedule ON tasks (schedule, due_at DESC);
CREATE INDEX IF NOT EXISTS tasks_unposted ON tasks (due_at) WHERE result IS NOT NULL;

-- The main chat the gateway made for a person and one of their agents.
CREATE TABLE IF NOT EXISTS main_chats (
  owner    text NOT NULL,
  agent    text NOT NULL,
  chat_id  text NOT NULL,
  PRIMARY KEY (owner, agent)
);

-- A person's own notification settings: quiet hours as local times
-- ("22:00"), both empty for off.
CREATE TABLE IF NOT EXISTS notify_settings (
  owner       text PRIMARY KEY,
  quiet_from  text NOT NULL DEFAULT '',
  quiet_to    text NOT NULL DEFAULT '',
  daily_max   int NOT NULL DEFAULT 10 CHECK (daily_max BETWEEN 0 AND 1000),
  results_on  boolean NOT NULL DEFAULT true,
  CHECK ((quiet_from = '') = (quiet_to = ''))
);

-- Notifications held by quiet hours; emptied per owner when they end.
CREATE TABLE IF NOT EXISTS notify_queue (
  id         bigserial PRIMARY KEY,
  owner      text NOT NULL,
  kind       text NOT NULL CHECK (kind IN ('result', 'approval', 'extend', 'paused')),
  subject    text NOT NULL,
  queued_at  bigint NOT NULL
);
CREATE INDEX IF NOT EXISTS notify_queue_owner ON notify_queue (owner);

-- Result notifications sent per owner per local day ("2026-12-01").
CREATE TABLE IF NOT EXISTS notify_counts (
  owner      text NOT NULL,
  local_day  text NOT NULL,
  sent       int NOT NULL DEFAULT 0,
  PRIMARY KEY (owner, local_day)
);

-- A way in to a person's schedules page: only the secret's hash is kept.
CREATE TABLE IF NOT EXISTS page_grants (
  id             text PRIMARY KEY,
  owner          text NOT NULL,
  secret_sha256  text NOT NULL,
  expires_at     bigint NOT NULL
);
-- The page a grant opens (specs/024): `schedules` or `memories`, never both.
ALTER TABLE page_grants ADD COLUMN IF NOT EXISTS page text NOT NULL DEFAULT 'schedules';

REVOKE ALL ON schedules, tasks, main_chats, notify_settings, notify_queue, notify_counts, page_grants FROM PUBLIC;
REVOKE ALL ON schedules, tasks, main_chats, notify_settings, notify_queue, notify_counts, page_grants FROM sesh_gateway;
-- No DELETE on schedules: a cancelled or ended one stays in the history.
GRANT INSERT, SELECT, UPDATE ON schedules TO sesh_gateway;
GRANT INSERT, SELECT, UPDATE, DELETE ON tasks, main_chats, notify_settings, notify_queue, notify_counts, page_grants TO sesh_gateway;
GRANT USAGE ON SEQUENCE notify_queue_id_seq TO sesh_gateway;

-- Long tasks (specs/023, ADR 0030; data-model.md). A task is one errand
-- an agent started in its owner's chat; the gateway works it in pieces.
-- Its owner, agent, chat and request never change.
CREATE TABLE IF NOT EXISTS long_tasks (
  id             text PRIMARY KEY,
  owner          text NOT NULL,
  agent          text NOT NULL,
  chat_id        text NOT NULL,
  title          text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 60),
  request        text NOT NULL CHECK (char_length(request) BETWEEN 1 AND 2000),
  state          text NOT NULL
                 CHECK (state IN ('due', 'running', 'waiting', 'done', 'failed', 'cancelled', 'expired')),
  waiting_for    text NOT NULL DEFAULT '' CHECK (waiting_for IN ('', 'approval', 'login')),
  waiting_ref    text NOT NULL DEFAULT '',
  waiting_since  bigint,
  pieces         int NOT NULL DEFAULT 0,
  failures       int NOT NULL DEFAULT 0,
  next           text NOT NULL DEFAULT '' CHECK (char_length(next) <= 500),
  created_at     bigint NOT NULL,
  deadline       bigint NOT NULL,
  ended_at       bigint,
  ended_by       text NOT NULL DEFAULT ''
                 CHECK (ended_by IN ('', 'agent', 'person', 'operator', 'limit', 'failures', 'agent_gone', 'unlinked')),
  result         text,
  posted_at      bigint,
  CHECK (posted_at IS NULL OR result IS NULL),
  CHECK ((state = 'waiting') = (waiting_for <> ''))
);
CREATE INDEX IF NOT EXISTS long_tasks_owner ON long_tasks (owner, created_at DESC);
CREATE INDEX IF NOT EXISTS long_tasks_live ON long_tasks (created_at) WHERE state IN ('due', 'running', 'waiting');

-- One row per call a task's piece or a scheduled run made. `summary`
-- holds content the agent read: it is the owner's alone, and goes with
-- its task or run.
CREATE TABLE IF NOT EXISTS task_steps (
  id         bigserial PRIMARY KEY,
  long_task  text REFERENCES long_tasks (id) ON DELETE CASCADE,
  run        text REFERENCES tasks (id) ON DELETE CASCADE,
  piece      int NOT NULL DEFAULT 0,
  at         bigint NOT NULL,
  connector  text NOT NULL,
  method     text NOT NULL,
  effect     text NOT NULL CHECK (effect IN ('read', 'change')),
  outcome    text NOT NULL
             CHECK (outcome IN ('ok', 'refused', 'pending', 'approved', 'denied', 'expired', 'error', 'repeated')),
  confirmed  boolean NOT NULL DEFAULT false,
  digest     text NOT NULL DEFAULT '',
  summary    text NOT NULL DEFAULT '' CHECK (char_length(summary) <= 500),
  CHECK ((long_task IS NULL) <> (run IS NULL))
);
CREATE INDEX IF NOT EXISTS task_steps_task ON task_steps (long_task, id);
CREATE INDEX IF NOT EXISTS task_steps_run ON task_steps (run, id);

REVOKE ALL ON long_tasks, task_steps FROM PUBLIC;
REVOKE ALL ON long_tasks, task_steps FROM sesh_gateway;
GRANT INSERT, SELECT, UPDATE, DELETE ON long_tasks, task_steps TO sesh_gateway;
GRANT USAGE ON SEQUENCE task_steps_id_seq TO sesh_gateway;

-- The index (specs/027, ADR 0034; data-model.md): everything a person
-- has that can be found, one owner per row. An item is one thing of a
-- registered kind; its passages are what a search matches. Features use
-- the gateway's `index` module, never these tables. The vector column
-- (`index_passages.embedding`) is sized from `[gateway.search]
-- dimensions` by `sesh up`, not here: no model's size is written down.
CREATE TABLE IF NOT EXISTS index_items (
  id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  owner       text NOT NULL,
  kind        text NOT NULL,
  ref         text NOT NULL CHECK (char_length(ref) BETWEEN 1 AND 200),
  title       text NOT NULL DEFAULT '' CHECK (char_length(title) <= 500),
  fields      jsonb NOT NULL DEFAULT '{}',
  cut         boolean NOT NULL DEFAULT false,
  expires_at  bigint,
  updated_at  bigint NOT NULL,
  UNIQUE (owner, kind, ref)
);
CREATE INDEX IF NOT EXISTS index_items_expires ON index_items (expires_at) WHERE expires_at IS NOT NULL;
CREATE TABLE IF NOT EXISTS index_passages (
  id           bigserial PRIMARY KEY,
  item         uuid NOT NULL REFERENCES index_items (id) ON DELETE CASCADE,
  owner        text NOT NULL,
  kind         text NOT NULL,
  seq          int NOT NULL,
  starts       int NOT NULL,
  ends         int NOT NULL,
  text         text NOT NULL,
  tsv          tsvector GENERATED ALWAYS AS (to_tsvector('simple', text)) STORED,
  embed_model  text,
  UNIQUE (item, seq)
);
CREATE INDEX IF NOT EXISTS index_passages_tsv ON index_passages USING gin (tsv);
CREATE INDEX IF NOT EXISTS index_passages_owner_kind ON index_passages (owner, kind);
-- A forgotten fact leaves the index in the same transaction, whoever
-- deletes it (specs/027 FR-011).
CREATE OR REPLACE FUNCTION index_forget_memory() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  DELETE FROM index_items WHERE owner = OLD.owner AND kind = 'memory' AND ref = OLD.id::text;
  RETURN OLD;
END $$;
DROP TRIGGER IF EXISTS memories_leave_index ON memories;
CREATE TRIGGER memories_leave_index AFTER DELETE ON memories
  FOR EACH ROW EXECUTE FUNCTION index_forget_memory();
REVOKE ALL ON index_items, index_passages FROM PUBLIC;
REVOKE ALL ON index_items, index_passages FROM sesh_gateway;
GRANT INSERT, SELECT, UPDATE, DELETE ON index_items, index_passages TO sesh_gateway;
GRANT USAGE ON SEQUENCE index_passages_id_seq TO sesh_gateway;

-- A person's files (specs/028, ADR 0036; data-model.md). The bytes stay
-- in Open WebUI; a row is what the gateway learned about one file: whose
-- it is, Open WebUI's id for it, and what was read from it. Its text is
-- also in the index, in passages, as kind `file`.
CREATE TABLE IF NOT EXISTS files (
  ref          text PRIMARY KEY,
  owner        text NOT NULL,
  webui_id     text NOT NULL,
  name         text NOT NULL CHECK (char_length(name) <= 300),
  kind         text NOT NULL CHECK (char_length(kind) <= 200),
  size         bigint NOT NULL,
  origin       text NOT NULL CHECK (origin IN ('sent', 'made', 'passed')),
  state        text NOT NULL CHECK (state IN ('waiting', 'read', 'unread')),
  why          text NOT NULL DEFAULT '',
  description  text NOT NULL DEFAULT '' CHECK (char_length(description) <= 400),
  subjects     text NOT NULL DEFAULT '' CHECK (char_length(subjects) <= 400),
  body         text NOT NULL DEFAULT '',
  created_at   bigint NOT NULL,
  read_at      bigint,
  UNIQUE (owner, webui_id)
);
CREATE INDEX IF NOT EXISTS files_owner ON files (owner, created_at);
REVOKE ALL ON files FROM PUBLIC;
REVOKE ALL ON files FROM sesh_gateway;
GRANT INSERT, SELECT, UPDATE, DELETE ON files TO sesh_gateway;

-- Who changed a memory, when and where (specs/031, ADR 0037): one row per
-- change, for its owner's card only. It never holds the memory's text,
-- and it goes when its memory does. `agent` is null for a change the
-- person or the operator made; `place_name` is a schedule's name or a
-- task's title.
CREATE TABLE IF NOT EXISTS memory_changes (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  memory      uuid NOT NULL REFERENCES memories (id) ON DELETE CASCADE,
  owner       text NOT NULL,
  kind        text NOT NULL CHECK (kind IN ('added', 'updated', 'edited', 'profile_on', 'profile_off')),
  agent       text,
  place       text NOT NULL CHECK (place IN ('chat', 'schedule', 'task', 'card', 'operator')),
  place_name  text NOT NULL DEFAULT '' CHECK (char_length(place_name) <= 200),
  at          bigint NOT NULL
);
CREATE INDEX IF NOT EXISTS memory_changes_memory ON memory_changes (memory, id);
REVOKE ALL ON memory_changes FROM PUBLIC;
REVOKE ALL ON memory_changes FROM sesh_gateway;
GRANT INSERT, SELECT, DELETE ON memory_changes TO sesh_gateway;

-- Which sites a person has a login stored for (specs/033, ADR 0039), so
-- their card can list and forget them: the secret store keeps a login
-- under a hash and can't say. A host name, when and by whom; never a
-- login.
CREATE TABLE IF NOT EXISTS site_logins (
  owner     text NOT NULL,
  site      text NOT NULL CHECK (char_length(site) <= 253),
  saved_at  bigint NOT NULL,
  saved_by  text NOT NULL CHECK (saved_by IN ('person', 'operator')),
  PRIMARY KEY (owner, site)
);
REVOKE ALL ON site_logins FROM PUBLIC;
REVOKE ALL ON site_logins FROM sesh_gateway;
GRANT INSERT, SELECT, UPDATE, DELETE ON site_logins TO sesh_gateway;

-- The version of this schema (specs/017, ADR 0024): one row per version
-- applied, recorded by `sesh up`. The gateway reads it at start and refuses
-- a version newer than its own; only the superuser writes it.
CREATE TABLE IF NOT EXISTS schema_version (
  version     int PRIMARY KEY,
  applied_at  timestamptz NOT NULL DEFAULT now(),
  sesh        text NOT NULL
);
REVOKE ALL ON schema_version FROM PUBLIC;
REVOKE ALL ON schema_version FROM sesh_gateway;
GRANT SELECT ON schema_version TO sesh_gateway;
