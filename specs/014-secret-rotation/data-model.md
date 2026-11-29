# Data model: Durable secret-store setup and secret rotation

## Secret (the `SECRETS` table, `crates/sesh-cli/src/secrets.rs`)

| Field | Type | Notes |
|---|---|---|
| `name` | text | A `secrets.env` key, or a pattern such as `AGENT_*_ROUTER_KEY` or `NTFY_PASSWORD_*`. |
| `class` | `Rotate`, `RotateSignsOut`, `Keep` or `SetupOnly` | Research R1. |
| `readers` | list of Compose services | The services recreated after a rotation. Empty for values only the CLI uses. |
| `apply` | how | One of: environment only; `Migration` (a Postgres role); `RedisPair`; `NtfyConfig`; `RouterKey`; `RuntimeFiles`; `ServiceAdmin(OpenWebUI \| Paperless \| Miniflux)`; `InfisicalClientSecret`; `PostgresSuperuser`. |
| `generated` | bool | Whether `sesh init` and `up` make it. `GENERATED` is derived from this. |
| `purpose` | text | One line for `sesh secret list`. |
| `where_to_change` | text, for `SetupOnly` | For example "Infisical's settings, as admin@sesh.local". |
| `derived_from` | key name, optional | A key `up` fills from this one's current value when it's missing, instead of refusing (research R2). Today only `LITELLM_SALT_KEY`, from `LITELLM_MASTER_KEY`. |

Validation:
- Every `${VAR}` in `deploy/compose.yaml` that names a `secrets.env` key matches a row.
- Every reader is a Compose service.
- Every key sesh writes matches a row.

## Secrets backup

- **Path:** `$SESH_DATA_DIR/backups/secrets/secrets.env.<YYYYMMDDTHHMMSSZ>`. The file is 0600, in a 0700 directory.
- **When:** written before each rotation and each `reset-store`.
- **Pruning:** only the newest ten are kept.

## Key record

- **Path:** `$SESH_DATA_DIR/secrets-meta.toml`, mode 0600.
- **Contents:** for each key in the install, `created` and `rotated` (UTC seconds), names only, never a value.
- **When:** `Secrets::save` keeps the key set in step with the file. A rotation sets `rotated` once its checks pass. An install without the file gets one from its current keys on the next `sesh up`.
- **Use:** the up guard's "lost or new" test (research R2), and `sesh secret list`'s last-rotated column.

## Rotation lock

- **Path:** `$SESH_DATA_DIR/.rotate.lock`, created exclusively, holding the process id.
- **Stale locks:** a lock whose process is gone is taken over, and the command says so.

## Setup progress

These are the values in `secrets.env`, in the order they are saved:

1. `INFISICAL_ADMIN_TOKEN` and `INFISICAL_ORG_ID`, from the bootstrap;
2. `INFISICAL_PROJECT_ID`;
3. `INFISICAL_GATEWAY_IDENTITY_ID`, which is new;
4. `INFISICAL_GATEWAY_CLIENT_ID`, once universal auth is enabled;
5. `INFISICAL_GATEWAY_CLIENT_SECRET` and `INFISICAL_GATEWAY_CLIENT_SECRET_ID` (new);
6. the project membership, which saves no value (only "done" is implied, by the next run finding it).

Then, on every `sesh up` until it exists, sesh's own admin login (research R4a):

7. `INFISICAL_ADMIN_IDENTITY_ID`, from the bootstrap (or the organisation's identities, on an older install);
8. `INFISICAL_ADMIN_CLIENT_ID` and `INFISICAL_ADMIN_CLIENT_SECRET`.

Setup is complete when step 5's values exist and the membership was confirmed. Every step is resumable from the values saved before it.

## Stack has data (the up guard)

The stack has data when either of these is true:
- `INFISICAL_ORG_ID` is in `secrets.env`;
- Docker has the project's Postgres volume: the project name `sesh` plus the `postgres-data` volume in `deploy/compose.yaml`, read from the file rather than written as a literal.
