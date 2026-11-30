# Data model: Hardening

## Gateway settings (`gateway.toml`, written by `sesh up`)

| Field | Default | Meaning |
| --- | --- | --- |
| `reply_limits.default_bytes` | 2 MiB | Largest reply any connector reads |
| `reply_limits.docs_bytes` | 16 MiB | Paperless JSON replies (document text) |
| `reply_limits.google_bytes` | 8 MiB | Google API replies |
| `feed_allow` | `[]` | Hosts whose private addresses a feed may use; stub mode's relaxation only |
| `login_failures_per_minute` | 20 | Failed agent logins per source before 429 |
| `audit.retention_days` | 365 | Rows older than this are deleted daily (never < 30) |
| `audit.alert_refusals` | 10 | Refusals per agent in a window that push an alert |
| `audit.alert_window_minutes` | 60 | The window |
| `audit.operator_topic` | `sesh_operator` | The operator's ntfy topic |

## `sesh.toml`

`[gateway.audit]`, `[gateway.reply_limits]`, `gateway.feed_allow` and `gateway.login_failures_per_minute`: `sesh.toml`'s `[gateway]` table is the gateway's settings, rendered into `gateway.toml` by `sesh up`. Validation refuses `retention_days < 30` and zeros, so every command names a bad value.

## Database (`gateway`)

- `audit_prune(keep_days int) RETURNS bigint`: `SECURITY DEFINER`, owner `sesh`. It raises on `keep_days < 30`, and deletes up to 10,000 rows with `at < now() - keep_days * interval '1 day'`. `EXECUTE` goes to `sesh_gateway` only.
- `CREATE INDEX IF NOT EXISTS audit_at ON audit (at)`.
- **Aggregated login rows:** existing columns.
  - `agent = 'unknown'`, `outcome = 'refused'`;
  - `reason = '<n> failed logins from <source>'`;
  - `args_summary = {"source": "<addr or /64>", "count": n}`.
- **Retention rows:**
  - `agent = 'gateway'` (or `'operator'` from `sesh audit prune`), `outcome = 'allowed'`;
  - `reason = 'retention: deleted <n> rows older than <d> days'`.
- **Schema version 3** (2 is 018's): step 3 only marks the version, since `gateway.sql` creates the function.

## In memory (gateway)

- **Login limiter:** source → (window start, failures, failures not yet audited). At most 4,096 sources; when full, the oldest window is evicted after its pending count is flushed.
- **Refusal windows:** agent → (window start, count, pushed). At most 1,024 entries.

## Secrets

`NTFY_OPERATOR_PASSWORD`: generated, `rotate-signs-out`, readers `ntfy`, applied as Settings (the ntfy config's hash).

## ntfy

- The gateway may write `sesh_operator`.
- The reader `sesh_operator` may read only it.
