# Data model: Approvals redesign

## Approval request (changed)

The `approvals` table in the gateway database (specs/004, extended):

| Field | Type | Notes |
|---|---|---|
| id | text | Unchanged. |
| agent, connector, method | text | Unchanged. |
| fingerprint | text | SHA-256 of the agent, connector, method and canonical arguments; for a browser click or upload, of the arguments and the page target together. |
| shown_text | text | Now only the gateway's one-line description; never values. |
| secret_sha256 | text | Unchanged. |
| created_at, expires_at | bigint | Unchanged. |
| state | text | `pending`, `running`, `done`, `denied` or `expired`. `approved` and `used` remain valid for rows from before 012 only. |
| reason | text | Unchanged: why it was denied. |
| decided_at | bigint | When the person decided. |
| used_at | bigint | Old rows only. |
| **execution** | text, nullable | The execution that asked. The run's audit entry uses it. |
| **args** | jsonb, nullable | The exact arguments. Erased on delivery, denial or expiry, or when an undelivered outcome's `hold_until` passes (R7, R8). |
| **fields** | jsonb, nullable | `[[label, value, kind], …]`, as shown to the person. Erased with `args`. |
| **target** | jsonb, nullable | Browser only: `{host, label, kind, n}` or `{site}`. Erased with `args`. |
| **ran_at** | bigint, nullable | When the run started. |
| **outcome** | text, nullable | `done`, `refused`, `failed` or `unknown`. |
| **outcome_text** | text, nullable | What the person and the agent read, with no secret and no content beyond the connector's own confirmation. |
| **result** | jsonb, nullable | The run's result, cut to `max_result_bytes`. Erased with `args`. |
| **hold_until** | bigint, nullable | `ran_at` plus `approval_outcome_hold_secs`: until when an undelivered outcome is kept. |
| **delivered_at** | bigint, nullable | When the outcome was given to the agent. Set once, by a compare-and-set; the request is closed from then on. |

### State transitions

```text
pending ──approve (compare-and-set)──▶ running ──run finished──▶ done(outcome)
   │                                       │
   │                                       └──gateway start finds it──▶ done(unknown)
   ├──deny──▶ denied
   └──TTL passed──▶ expired
```

- Only `pending → running` starts a run, and only the update that wins starts it.
- A `done` request's outcome is delivered at most once: setting `delivered_at` is a compare-and-set. A delivered request answers no identical call; that call is a new request.
- `done`, `denied` and `expired` are final.
- The sweep never changes a state, apart from `pending → expired`. It only erases `args`, `fields`, `target` and `result`.
- Every move to `denied` or `expired` erases those columns in the same update.

### Validation

- A request is created only with `args` and `fields`, plus `target` for a browser click or upload.
- `fields` labels come from the gateway's key-field declarations or the gate's own text, never from the agent. Argument names appear only as the labels of extra fields.
- `outcome_text` passes through `redact::reason` (ADR 0016).

## Key field (new, in `MethodDescriptor`)

| Field | Type | Notes |
|---|---|---|
| arg | string | The argument's name in the method's schema. |
| label | string | The gateway's label, such as "To". |
| kind | `text`, `address`, `addresses`, `time` or `other` | `text` keeps line breaks and tabs; `address` and `addresses` flag non-ASCII characters; `time` and `other` are one line, with line breaks shown as markers. |

`MethodDescriptor` also gains `done_word` (string, optional): the word the outcome text uses, such as "sent". Without it the outcome says "done".

Each method that can ask the person declares its key fields in `APPROVAL_DISPLAY` (`connectors/mod.rs`), and a unit test checks every one has them.

## Gateway settings (changed)

| Setting | Default | Notes |
|---|---|---|
| `approval_outcome_hold_secs` | 86400 | How long an outcome nobody has collected is kept. It must be at least `approval_ttl_secs`. |

## Audit entry (unchanged form)

| Event | outcome | reason |
|---|---|---|
| The person's decision | as today | as today: `approval <id> approved` or `approval <id> denied` |
| The approved run | `allowed`, or `failed` | `approved <id>; credential …; owner …`, as an approved re-run's today |
| A run refused by the re-check | `refused` | `approved <id>, not run: <check>` |
| The outcome delivered to an identical call | `allowed` or `refused` | `outcome of approval <id> delivered; not run again` |
