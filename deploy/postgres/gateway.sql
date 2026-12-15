-- The logins and databases, idempotent. Run by `sesh up` and `sesh restore`
-- as the superuser through psql on stdin, before any service starts, after
-- `\set gateway_pw '...'`, `\set sweeper_pw '...'` and one `\set <role>_pw '...'` line per service
-- role; never logged. Then, for each service database, `\c <database>` and
-- deploy/postgres/owners.sql, which gives everything in it to the
-- database's owner (what `sesh restore` put back as the superuser).
\set ON_ERROR_STOP on

-- A login per adopted service, named after it and its database, that owns
-- only that database: never the superuser (specs/007 research.md R1,
-- ADR 0010).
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

-- The gateway's database, owned by the superuser: its tables are the
-- gateway's schema, which `sesh up` takes from the gateway image
-- (`sesh-gateway schema`, ADR 0043 d25) and applies after this file.
SELECT 'CREATE DATABASE gateway' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'gateway') \gexec
-- Each service's database, owned by its login.
SELECT 'CREATE DATABASE openwebui OWNER openwebui' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'openwebui') \gexec
SELECT 'CREATE DATABASE litellm OWNER litellm' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'litellm') \gexec
SELECT 'CREATE DATABASE infisical OWNER infisical' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'infisical') \gexec
SELECT 'CREATE DATABASE paperless OWNER paperless' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'paperless') \gexec
SELECT 'CREATE DATABASE miniflux OWNER miniflux' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'miniflux') \gexec

DO $$ BEGIN
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'sesh_gateway') THEN
    CREATE ROLE sesh_gateway LOGIN;
  END IF;
END $$;
ALTER ROLE sesh_gateway PASSWORD :'gateway_pw';

-- The gateway's second login, for the core's sweeps across every owner
-- (specs/086, ADR 0082): the only role the owner policy lets see every
-- owner's rows. It holds the gateway's rights by membership; the
-- gateway's own login can't become it.
DO $$ BEGIN
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'sesh_sweeper') THEN
    CREATE ROLE sesh_sweeper LOGIN;
  END IF;
END $$;
ALTER ROLE sesh_sweeper LOGIN PASSWORD :'sweeper_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
GRANT sesh_gateway TO sesh_sweeper;

-- Only a database's own login may connect to it (and the superuser).
REVOKE CONNECT ON DATABASE gateway FROM PUBLIC;
REVOKE CONNECT ON DATABASE openwebui FROM PUBLIC;
REVOKE CONNECT ON DATABASE litellm FROM PUBLIC;
REVOKE CONNECT ON DATABASE infisical FROM PUBLIC;
REVOKE CONNECT ON DATABASE paperless FROM PUBLIC;
REVOKE CONNECT ON DATABASE miniflux FROM PUBLIC;
GRANT CONNECT ON DATABASE gateway TO sesh_gateway;
GRANT CONNECT ON DATABASE gateway TO sesh_sweeper;
GRANT CONNECT ON DATABASE openwebui TO openwebui;
GRANT CONNECT ON DATABASE litellm TO litellm;
GRANT CONNECT ON DATABASE infisical TO infisical;
GRANT CONNECT ON DATABASE paperless TO paperless;
GRANT CONNECT ON DATABASE miniflux TO miniflux;
-- The default databases too: a service login reaches only its own.
REVOKE CONNECT ON DATABASE sesh FROM PUBLIC;
REVOKE CONNECT ON DATABASE postgres FROM PUBLIC;

\c gateway

-- Nothing but what `sesh up` makes is created here.
REVOKE CREATE ON SCHEMA public FROM PUBLIC;

-- The schema's steps `sesh up` applied (ADR 0043 d25, d30): each part's
-- (`core` or a feature's id, which may hold underscores) numbered steps,
-- once each, recorded in the step's own transaction. `sesh up` refuses a
-- database holding a step the gateway image doesn't know. Only the
-- superuser reads or writes it.
CREATE TABLE IF NOT EXISTS schema_steps (
  part        text NOT NULL CHECK (part ~ '^[a-z][a-z0-9_]{0,31}$'),
  n           int NOT NULL CHECK (n > 0),
  sesh        text NOT NULL,
  applied_at  timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (part, n)
);
REVOKE ALL ON schema_steps FROM PUBLIC;
