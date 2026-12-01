# Data model: Long tasks

Schema 5 (`deploy/postgres/steps/5.sql`). Times are seconds since 1970.

## `long_tasks`

| Field | Type | Rule |
| --- | --- | --- |
| `id` | text, primary key | random |
| `owner` | text | from the calling agent's owner, never an argument |
| `agent` | text | the calling agent |
| `chat_id` | text | the stored chat of the turn that started it, checked to be the owner's; `''` (a temporary chat) means their main chat with the agent; fixed |
| `title` | text | 1 to 60 characters |
| `request` | text | 1 to 2000 characters; fixed |
| `state` | text | `due`, `running`, `waiting`, `done`, `failed`, `cancelled`, `expired` |
| `waiting_for` | text | `''`, `approval`, `login` |
| `waiting_ref` | text | the approval request's id or the site; `''` otherwise |
| `waiting_since` | bigint, null | |
| `pieces` | int | pieces started; at most `max_pieces` |
| `failures` | int | pieces failed in a row |
| `next` | text | the agent's last `checkpoint` note, at most 500 characters; untrusted |
| `created_at` | bigint | |
| `deadline` | bigint | `created_at + max_hours` |
| `ended_at` | bigint, null | |
| `ended_by` | text | `''`, `agent`, `person`, `operator`, `limit`, `failures`, `agent_gone`, `unlinked` |
| `result` | text, null | held only until posted |
| `posted_at` | bigint, null | `result` is null once set |

State transitions:

- `due` → `running` (the scheduler starts a piece) → `due` (checkpoint
  or cut short), `waiting`, `done` or `failed`.
- `waiting` → `due` when what it waits for is decided, supplied or
  expired.
- any live state → `cancelled` (person or operator) or `expired` (the
  deadline or the piece limit).
- A restart turns `running` into `due`; the piece counts.

## `task_steps`

| Field | Type | Rule |
| --- | --- | --- |
| `id` | bigserial | |
| `long_task` | text, null | references `long_tasks` |
| `run` | text, null | references `tasks` (a scheduled run); exactly one of the two is set |
| `piece` | int | which piece |
| `at` | bigint | |
| `connector`, `method` | text | |
| `effect` | text | `read` or `change` |
| `outcome` | text | `ok`, `refused`, `pending`, `approved`, `denied`, `expired`, `error`, `repeated` |
| `confirmed` | boolean | the method is in `connectors::CONFIRMS` and the reply succeeded |
| `digest` | text | of method and arguments, for changes; `''` for reads |
| `summary` | text | at most 500 characters of the result's text; content |

Deleting a `long_tasks` or `tasks` row deletes its steps.

## Settings (`[gateway.tasks]`)

| Setting | Default | Bounds |
| --- | --- | --- |
| `max_per_owner` | 3 | 1 to 20 |
| `max_hours` | 24 | 1 to 168 |
| `max_pieces` | 20 | 1 to 100 |
| `piece_secs` | 300 | 30 to 1800 |
| `retry` | 2 | 0 to 5 |
| `retention_days` | 30 | 0 to 365 |
