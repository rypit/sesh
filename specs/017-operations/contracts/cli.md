# Contract: CLI

## `sesh backup`

```
sesh backup
```

- Writes `backups/sesh-<UTC>.tar.gz` (0600).
- Prints:

  ```
  backed up to backups/sesh-20261130T120000Z.tar.gz (412 MB): 6 databases, 9 volumes, sesh's files
  keep it as safe as the server: it holds every secret
  ```
- Starts Postgres if it's down. Pauses each writer only while its own volume is copied.
- **Refusals,** each with exit code 2, leaving no archive:
  - not enough free disk (it names how much is needed);
  - Docker unavailable;
  - another backup or rotation running (the `.rotate.lock`).

## `sesh restore`

```
sesh restore <archive> [--replace]
```

- **Checks, before any change:**
  1. every checksum;
  2. the format;
  3. the versions;
  4. that the target holds no sesh data: no data directory `secrets.env`, and no `sesh_*` volume.
- **`--replace`:** it backs up the existing data first, then removes the stack and its volumes.
- **Prints:**

  ```
  restored from <archive> (sesh 0.1.0, schema 1): 6 databases, 9 volumes, sesh's files
  run `sesh up` to start it
  ```
- **Refusals** (exit 2, nothing changed):
  - "archive is damaged (<entry>)";
  - "archive is from sesh X / schema N; this is sesh Y / schema M";
  - "sesh data already exists here; restore over it with --replace (it backs up first)".

## `sesh up` (schema)

| Situation | Report |
|---|---|
| A step is applied | `backed up to <archive> before upgrading the schema`, then `schema 1 → 2` |
| The schema is newer than the CLI (exit 2) | `the stored data is schema N, newer than this sesh (schema M): install the newer sesh, or restore <newest pre-upgrade backup>` |
| The image is older than the schema (exit 2) | `the gateway image supports schema M, but the stored data is schema N: use the matching image (sesh-gateway:dev from this checkout), or restore <backup>` |

## `sesh doctor`

- **`versions`:** pass, warn or fail, as in research R7.
- **`phone`:** a warning per research R9, each with its fix.

## `sesh.toml`

```toml
[ports]
admin = 7005

[ntfy]
base_url = "http://127.0.0.1:8090"
upstream_base_url = "https://ntfy.sh"
```
