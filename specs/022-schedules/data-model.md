# Data model: Schedules

All in the gateway's database (`deploy/postgres/gateway.sql`), added by
schema step 4. Times are seconds since 1970 unless said otherwise. No
table is readable by an agent.

## `schedules`

| Field | Notes |
|---|---|
| `id` | short random id |
| `owner`, `agent` | from the proposing agent's token; never change |
| `name` | at most 60 characters |
| `request` | the text each run is given; at most 2,000 characters; never changes |
| `trigger` | JSON, one of the three kinds below; never changes |
| `ends_at` | always set; at most `schedule_max_days` (90) after approval or the last extension |
| `period_secs` | what an extension adds: `ends_at` minus the approval time, as first set |
| `state` | `active`, `paused`, `cancelled`, `ended` |
| `paused_why` | `person`, `operator`, `failures`, `agent_gone`, `unlinked`, or empty |
| `chat_id` | the Open WebUI chat it posts to; empty means the main chat |
| `loud` | may notify during quiet hours |
| `next_run_at` | when it is next due; empty when not active |
| `failures` | failed runs or checks in a row |
| `page_digest` | for a page watch: SHA-256 of the last text; else empty |
| `approved_request` | the approval request that made it |
| `created_at`, `ended_by` | `ended_by`: `person`, `agent`, `operator`, or `date` |

**Trigger**

- `{"every_minutes": n}`: n at least `schedule_min_minutes` (30).
- `{"at": "07:00", "days": ["mon", …]}`: local time in `time_zone`.
- `{"watch": "<url>", "every_minutes": n}`: the address must be public,
  and the agent must have `browser`.

**States**

```text
(approved) → active ⇄ paused
active or paused → cancelled   (person, agent, operator)
active or paused → ended       (ends_at passed)
```

Nothing leaves `cancelled` or `ended`. Resuming sets `next_run_at` to
the next time, never a missed one.

**Rules**

- At most `schedules_max_per_owner` (20) in `active` or `paused`.
- A schedule is made only by the gateway running an approved
  `schedule.propose`.

## `tasks`

One row per run or check.

| Field | Notes |
|---|---|
| `id`, `schedule` | |
| `due_at`, `started_at`, `ended_at` | |
| `kind` | `run`, or `check` (a page watch that found no change) |
| `status` | `waiting`, `running`, `done`, `nothing`, `cut_short`, `failed`, `skipped` |
| `result` | the reply's text, only until it is posted; then cleared |
| `posted_at` | empty while a result waits to be posted |
| `requests` | the approval requests the run asked, for cards and later outcomes |
| `error` | a short reason, at most 120 characters, no content |

A `running` row with no `ended_at` after a restart becomes `failed`
("interrupted"). Rows older than `audit.retention_days` are deleted with
the audit log's daily task.

## `main_chats`

`(owner, agent) → chat_id`: the main chat the gateway made. Replaced when
a post finds it gone.

## `notify_settings`

One row per owner: `quiet_from`, `quiet_to` (local times, both empty for
off), `daily_max` (10), `results_on` (true).

## `notify_queue`

Notifications held by quiet hours: `owner`, `kind` (`result`, `approval`,
`extend`, `paused`), `subject` (a schedule or request id), `queued_at`.
Emptied per owner when their quiet hours end, as one notification.

## `notify_counts`

`(owner, local_day) → sent`: result notifications sent that day.

## `page_grants`

A way in to a person's schedules page: `id`, `owner`, `secret_sha256`,
`expires_at` (30 days). The secret itself is never stored.

## Outside the database

- **Chat keys**: one per linked person, issued by Open WebUI's admin
  route in `sesh up`, kept in the secret store and read only by the
  gateway. A `SECRETS` row describes the class.
- **Runtime API keys**: already made by `sesh up` for each runtime; the
  gateway becomes a reader, from its read-only config folder.
- **Settings** (`[gateway.schedules]` in `sesh.toml`): `min_minutes`,
  `max_per_owner`, `max_days`, `run_steps`, `run_secs`, `pause_after`
  (5); and `[gateway] time_zone`.
