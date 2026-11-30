# CLI contract: Hardening

## `sesh audit`

```
sesh audit [--owner <user>] [--agent <agent>] [--connector <c>] [--outcome allowed|refused|failed|attempted]
           [--since <time>] [--until <time>] [--limit <n>] [--json]
```

- **Times:** RFC 3339, `YYYY-MM-DD`, or relative (`30m`, `24h`, `7d`).
- **`--limit`:** 50 by default, at most 10,000.
- **Output:** newest first, one line per row: `<at> <agent> <connector>.<method> <outcome> <reason>`. With `--json`, an array of `{at, agent, execution, connector, method, outcome, reason, args_summary}`.
- **Refusals** (exit 2), each before any query:
  - an unknown owner or agent name;
  - a connector not in `CONNECTOR_NAMES`;
  - an outcome not in the set;
  - an unreadable time.
- **Postgres not running:** "start the stack with `sesh up` first" (exit 2).

## `sesh audit prune`

- Deletes rows older than `[gateway.audit] retention_days` through `audit_prune()`, in batches.
- Prints "deleted N audit rows older than D days".
- Writes one row with agent `operator` when it deleted any.

## `sesh up`

When the operator's ntfy password is new, `sesh up` prints: "operator alerts go to ntfy topic sesh_operator; subscribe as sesh_operator with the password NTFY_OPERATOR_PASSWORD in secrets.env (not shown)".

## `sesh doctor`

- `audit-refusals` uses `[gateway.audit] alert_refusals` and `alert_window_minutes`.
- A `retention_days` under 30 is refused when `sesh.toml` is loaded, so every command names it.
