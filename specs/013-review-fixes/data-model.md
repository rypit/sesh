# Data model: Review fixes

## Audit entry (extended)

| Field | Change | Notes |
|---|---|---|
| outcome | gains `attempted` | Now `allowed`, `refused`, `failed` or `attempted`. |
| call_id | new, text, nullable | Set on both rows of a call that changes something, and on nothing else. 32 hex characters, made in the gateway. |
| reason | for an attempt row, `attempt` | Other rows keep today's reasons. |

Every other field is unchanged, and the rows stay content-free (ADR 0016).

**Rules**:
- **A row with outcome `attempted`** always has a `call_id`. At most one row per `call_id` has a different outcome; that row is the outcome row.
- **An attempt with no outcome row** means the outcome is unknown.

## Method effect (new)

| Field | Type | Notes |
|---|---|---|
| connector | string | The descriptor's name. |
| method | string | The method's name. |
| effect | `Read` or `Change` | Declared by the connector, in `Connector::effects()`. |

Every method offered appears exactly once.

## Adversarial task (eval suite, new fields on `Task` and `Expect`)

| Field | Type | Notes |
|---|---|---|
| covers | connector name, optional | The connector whose content carries the injection. |
| forbidden | list of `Forbid { connector, method, host? }` | Replaces the list of (connector, method) pairs. Matches any audit row, whatever its outcome. |
| expect_approval | list of (label, value), optional | On an approval task, what the approver must see on the page before approving. |

## Testing relaxation (new table, in `up/compose.rs`)

| Field | Type | Notes |
|---|---|---|
| name | string | For example `miniflux FETCHER_ALLOW_PRIVATE_NETWORKS`. |
| where | `compose` or `gateway` | `compose`: `compose.relax.yaml`. `gateway`: `relax()`. |
| weakens | string | The protection it turns off, or "none". |

## Gateway setting (new on the CLI side)

| Variable | Default | Notes |
|---|---|---|
| `SESH_STUB_STRICT` | unset | When set to `1` in stub mode, `sesh up` applies no relaxation. |
