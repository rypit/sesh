# Data model: Operations

## Archive (`backups/sesh-<UTC>.tar.gz`, mode 0600)

| Entry | Contents |
|---|---|
| `manifest.json` | `{format: 1, sesh: "<version>", schema: N, created_at, databases: [...], volumes: [...], entries: {path: sha256}}` |
| `db/<name>.dump` | `pg_dump -Fc` of `gateway`, `openwebui`, `litellm`, `infisical`, `paperless`, `miniflux` |
| `volumes/<volume>.tar` | the volume's files; names without the `sesh_` project prefix |
| `files/...` | `sesh.toml`, `secrets.env`, `secrets-meta.toml`, `gateway/*`, `agents/**` from the data directory, with their modes |

**Rules:**
- every entry but the manifest is in `entries`;
- restore refuses a missing entry, a wrong checksum, `format` other than 1, or a `sesh` or `schema` newer than its own.

**Kept:**
- every archive the operator makes;
- the newest 5 made automatically before a schema step, named `sesh-<UTC>-pre-upgrade.tar.gz`.

## Schema version (`schema_version`, gateway database)

| Column | Type | Notes |
|---|---|---|
| `version` | int, primary key | one row per applied version |
| `applied_at` | timestamptz | |
| `sesh` | text | the CLI version that applied it |

**Grants and current version:**
- owned by the superuser; `sesh_gateway` may only SELECT;
- the current version is `max(version)`; no rows means a stack from before 017.

## `sesh.toml` additions

| Key | Default | Notes |
|---|---|---|
| `ports.admin` | 7005 | the admin listener, published on 127.0.0.1 only |
| `ntfy.base_url` | `http://127.0.0.1:8090` | as written today; set it to the tailnet name for phones |
| `ntfy.upstream_base_url` | `https://ntfy.sh` | iOS push; only a message id and a hashed topic go there |
