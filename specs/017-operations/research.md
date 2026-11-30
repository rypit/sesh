# Research: Operations

## R1. What a backup holds

**Decision**: An archive holds four parts.

| Part | What | How it's read |
|---|---|---|
| `db/<name>.dump` | Each Postgres database: `gateway`, `openwebui`, `litellm`, `infisical`, `paperless`, `miniflux` | `pg_dump -Fc` inside the Postgres container, as the superuser (R2) |
| `volumes/<volume>.tar` | Every volume that holds data: `open-webui-data`, `paperless-data`, `paperless-media`, `ntfy-data`, and each agent's `hermes-<agent>-data` and `browser-<agent>-profile` | A throwaway container with the volume mounted read-only runs `tar` (R3) |
| `files/` | From the data directory: `sesh.toml`, `secrets.env`, `secrets-meta.toml`, `gateway/` (agents, users, gateway settings) and `agents/` (tokens, env files, runtime config) | Read by the CLI |
| `manifest.json` | sesh version, schema version, time, the database and volume names, and a SHA-256 for every other entry | Written last |

**Left out:**
- **The Postgres data volume.** The dumps replace it, because a file copy of a running database isn't consistent.
- **Redis volumes:** caches and queues that rebuild.
- **Anything sesh generates on `sesh up`:** the `compose/` folder, `litellm.yaml`, and the Postgres login rules.
- **Bulk data the operator downloads:** `kiwix/`.
- **Eval runs** (`evals/`), and `backups/` itself.

**Rationale**: everything that can't be rebuilt, and nothing that can. The dumps restore into the databases `sesh up` creates, owned by each service's role (ADR 0010).

## R2. Consistent databases while the stack runs

**Decision**: `pg_dump -Fc` per database, through `docker compose exec -T postgres pg_dump -U sesh -Fc <db>`, with its output streamed to a file. pg_dump reads one consistent snapshot per database, without blocking writers (FR-006).

The Compose seam gains `exec_to_file(service, args, path)`. Today's `exec` reads its output as text, which would corrupt a binary dump.

Roles and passwords aren't dumped. The migration makes them from `secrets.env` on restore, as it does on every `sesh up`.

## R3. Volumes without torn files

**Decision**:
- `docker compose pause` the services that write a volume (Open WebUI, Paperless, ntfy, each agent runtime and browser) for the length of their volume's copy, then unpause them.
- The copy is `docker run --rm -v <volume>:/v:ro <postgres image> tar -C /v -cf - .`, streamed to a file. The Postgres image is already present, has `tar`, and needs no network (`--network none`).

**Rationale**: a pause freezes writers for seconds, so no file is half written. The stack keeps serving chats and approvals: the gateway, LiteLLM and Infisical aren't paused, and paused services resume within seconds (SC-002).

## R4. The archive file

**Decision**:
- **Format:** gzip-compressed tar, built by the CLI with the `tar` crate and `flate2` (already in the lock).
- **Location:** `backups/sesh-<UTC time>.tar.gz`, created with mode 0600 before anything is written to it.
- **Staging:** everything is staged in a private temporary folder under `backups/`, then packed. A failure deletes the staging folder and leaves no partial archive.
- **Disk check:** before starting, the CLI compares the databases' and volumes' size with the free space, and stops if there isn't room for twice that.
- **Checksums:** `manifest.json` lists a SHA-256 per entry. Restore checks them all before changing anything (FR-004).

**Alternatives considered**:
- **Shelling out to the host's `tar`:** platform differences, and harder to test.
- **One volume-level snapshot of everything:** not consistent for Postgres.

## R5. Restore

**Decision**: `sesh restore <archive> [--replace]`:

1. **Check the archive** before touching anything: unpack it to a private staging folder, verify every checksum, read the manifest, and refuse a newer sesh or schema version.
2. **Refuse over existing data** unless `--replace` is given. Existing data means either:
   - the data directory has a `secrets.env`;
   - any `sesh_*` volume exists.

   With `--replace`, it runs `sesh backup` first, then `docker compose down -v`.
3. **Put the files back:** `files/` goes into the data directory, with the same modes (0600 for secrets and tokens).
4. **Fill the volumes:** create each volume, then `docker run --rm -i -v <volume>:/v <postgres image> tar -C /v -xf -`.
5. **Restore the databases:**
   1. Start Postgres alone, on its new empty volume. Run the migration `sesh up` runs, which makes the roles with their passwords from `secrets.env`, and the databases.
   2. For each dump, drop its database and create it again, empty. The service databases are created with their owner, as the migration makes them.
   3. `pg_restore -U sesh --no-owner -d <db>` into it, as the superuser, so extensions (the gateway's `vector`) and every object restore whatever the dump holds.
   4. Run the migration again. Its hand-over step (`owners.sql`, ADR 0010) gives every object in each service database to that database's role. Its gateway part is idempotent, and restores the gateway's grants.
   5. Stop Postgres.
6. **Report:** "restored; run `sesh up`".

Then `sesh up` starts everything as usual:
- its key-record guard sees the restored `secrets-meta.toml` and the restored keys together;
- its schema check (R6) applies any steps from the archive's schema version up to the installed one, so an archive from an older sesh restores too.

**Why not restore into the migrated databases with `--clean`:** dropping and recreating the gateway's `vector` extension, or any object, as a non-superuser role fails. An empty database restored by the superuser, then handed over by the existing migration, doesn't.

**Rationale**: it reuses the migration, which already makes the roles, their passwords, the grants and the ownership hand-over.

## R6. Schema versions

**Decision**:
- `sesh_core::SCHEMA_VERSION` (starting at 1) is the gateway database's schema version, compiled into both the CLI and the gateway.
- The migration creates `schema_version (version int PRIMARY KEY, applied_at timestamptz, sesh text)`, owned by the superuser, with SELECT for `sesh_gateway`.
- **`sesh up`, before the gateway starts:**
  1. Read the highest recorded version: none on a stack from before this feature, or on a new one.
  2. **None, on a stack with data:** back up (FR-008), run the migration, record `SCHEMA_VERSION`.
  3. **Lower than `SCHEMA_VERSION`:** back up, then apply each step `deploy/postgres/steps/<n>.sql` from recorded+1 up to `SCHEMA_VERSION`. Each step runs in its own transaction with its version row. Then run the idempotent migration as today.
  4. **Higher than the CLI's `SCHEMA_VERSION`:** stop, naming both versions and the fix: install the newer sesh, or restore the backup.
  5. **Equal:** run the migration as today; no backup.
- **The gateway's own check (FR-009):** at start, the gateway reads the highest version, and exits with a clear message if it's higher than its own `SCHEMA_VERSION`. `sesh up` then reports the gateway's message from its logs.
- **The image before start:** `sesh up` also asks the gateway image directly, before starting it, with `sesh-gateway --version`, which prints its version and schema. It stops if the image supports less than the recorded schema.

**Version 1** is today's schema: audit, approvals, forms, memories, rules, and `schema_version` itself.

**Alternatives considered**: a migration framework (refinery, sqlx). It's one more dependency for what is a numbered list of files.

## R7. Version match

**Decision**:
- The gateway answers `GET /admin/version` with `{"version": "<CARGO_PKG_VERSION>", "schema": N}`.
- The doctor's new `versions` check compares that with the CLI's own:
  - **pass** when they're equal;
  - **warn**, naming both, when they differ;
  - **fail** when the gateway's schema is lower than what's recorded.

## R8. The admin listener

**Decision**:
- **The gateway** serves `/admin/*` on its own listener, `SESH_ADMIN_LISTEN`, which defaults to port 7005. It binds the same addresses the approvals listener binds today: loopback, and the gateway's address on `gateway-edge`. That's the gateway's own one-member edge network (ADR 0011), so no other container reaches it.
- **Compose** publishes `127.0.0.1:${SESH_ADMIN_PORT:-7005}:7005`. Tailscale serves the approvals port, not this one.
- **The approvals listener's router** loses every `/admin` route. An `/admin` path there falls to the router's "not found" (FR-011).
- **The CLI's `admin_url()`** uses `ports.admin` from `sesh.toml`, default 7005. `SESH_ADMIN_PORT` overrides it, as `SESH_APPROVALS_PORT` did.
- **The eval gateway** publishes its own admin port too, which `sesh eval` uses.
- **`layout.rs`:** `network_stack` and the doctor's layout check learn the new port.

**Rationale**:
- Since 004, the admin token alone has stood between the tailnet and the admin API.
- Binding to the edge address keeps the publish-to-loopback pattern every service uses (ADR 0011).
- This changes what talks to what, so ADR 0024 records it, and the architecture text changes. The diagram doesn't, since it shows no ports.

## R9. The phone check

**Decision**: the doctor's `phone` check warns, naming the setting or command, when:

| Condition | Fix it names |
|---|---|
| `gateway.approvals_base_url`'s host is a loopback address | set `approvals_base_url` to the tailnet name, and run `tailscale serve` for 7002 |
| Tailscale is running but doesn't serve 7002 | `tailscale serve --bg --https=7002 7002` |
| Tailscale is running but doesn't serve 8090 | `tailscale serve --bg --https=8090 8090` |
| `ntfy.base_url` is a loopback address | set `ntfy.base_url` to the tailnet name |
| `ntfy.upstream_base_url` is empty | set it, so iOS push arrives on time |

These are warnings, not failures, since a server with no phones is valid. Tailscale not installed is today's `tailscale-serve` warning.

**`sesh.toml` gains an `[ntfy]` table:**
- `base_url`, defaulting to `http://127.0.0.1:8090` as written today;
- `upstream_base_url`, defaulting to `https://ntfy.sh`.

The generated ntfy server config writes both. The upstream carries only a message id and a hashed topic, never content. The architecture already names it, as "iOS upstream = ntfy.sh".

## R10. Testing

**Unit tests:**
- the archive manifest and checksums;
- a damaged archive refused;
- a newer version refused;
- existing-data detection, and `--replace` backing up first;
- secret files keep mode 0600;
- schema-step ordering and the refusals;
- `admin_url` uses the new port;
- the phone check's cases;
- the ntfy config's upstream line.

**Stack test:** a new `ops_stack`, with a CI job:
1. Make a stack with:
   - a user, linked to Open WebUI;
   - an agent with a runtime;
   - a memory, a rule and a feed;
   - a Paperless document;
   - a stored credential;
   - an Open WebUI chat.
2. Run `sesh backup`.
3. Run `docker compose down -v`, and remove the data directory except the archive.
4. Run `sesh restore` with the archive, then `sesh up`.
5. Check each item is back, and `testcred` still works.

**It also checks:**
- `/admin` on 7002 is not found, from inside the stack and from the host;
- `sesh doctor` warns about the loopback link base;
- `sesh up` with the schema version raised in the table refuses to start the gateway;
- the log scan finds no secret value.

**`gateway_stack`, `isolation_stack` and `network_stack`** move to the new admin port wherever they use it.
