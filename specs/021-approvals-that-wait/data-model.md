# Data model: Approvals that wait

No schema change.

## Approval request (`approvals`, existing)

| Field | Change |
|---|---|
| `delivered_at` | Also set when a `denied` or `expired` request's notice is carried (`deliver_notice`), and when a `done` outcome is carried in a waiting reply. A request is announced once. |

A request is **decided** when its state is `done` (the run's `outcome`
is `done`, `refused`, `failed` or `unknown`), `denied` or `expired`.

## Gateway setting (`gateway.toml`)

| Setting | Default | Rule |
|---|---|---|
| `approval_wait_secs` | 60 | 0-240; 0 turns the wait off. The eval gateway uses 5. |

## Reply additions (`execute`, contracts/mcp.md)

- `approvals`: `[{id, call, outcome, text, result?}]`: this execution's
  requests decided within the wait.
- `notices`: `[{id, call, outcome, text, result?}]`: earlier requests
  decided since, delivered with this reply.
