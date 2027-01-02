# Data model: browser sessions

## `sessions` (core table, owner-scoped, forced row-level security)

One row a session. Read and written only by `core/sessions/life.rs`.

| Column | Type | Notes |
| --- | --- | --- |
| `id` | text, primary key | 32 hex characters, random. Never a secret: it is the delivery's key and part of a grant's `about`. |
| `owner` | text, not null | the agent's owner; the policy's column. |
| `agent` | uuid, not null | the agent whose session it is. |
| `feature` | text, not null | the declaring feature's id, as data (the core names none). |
| `run` | bigint, not null | the run that started it. No foreign key: the row is pruned with its run by `life`, which must drop the picture first. |
| `chat` | text | the run's chat, if it has one: what a chat's delete removes. |
| `state` | text, not null | `live` or `ended`. |
| `why` | text | null while live; `finished`, `stopped`, `unwatched`, `restarted` or `lost` once ended. |
| `persons` | boolean, not null, default false | true while it is live because the person started it again; no run holds it then. |
| `started_at`, `started_at_zone` | bigint, text | when it first started. |
| `ended_at`, `ended_at_zone` | bigint, text | when it last ended; null while live. |
| `site` | text | the host the page was on when it ended; kept only if it is a valid host name (1 to 253 characters). |
| `address` | text | where to start again from: `http:` or `https:`, at most 2048 characters. Never shown, logged, audited or given to an agent. |
| `picture` | boolean, not null, default false | whether a last picture is kept (in the blob store, named by `id`). |

Checks: `id ~ '^[0-9a-f]{32}$'`; `state IN ('live','ended')`; `why`
null exactly when `state = 'live'`; `ended_at` null exactly when
`state = 'live'`; lengths as above. Indexes: `(owner, run)`,
`(owner, chat)`, `(owner, ended_at)` where `picture`.

Rights for the gateway's role: select, insert, update (`state`, `why`,
`persons`, `ended_at`, `site`, `address`, `picture`), delete.

### Transitions

```text
            start (wait: a run takes the page)
   (none) ───────────────────────────────────▶ live (persons = false)
                                                 │
        end(finished | stopped | lost |          │
            restarted)                           ▼
   live ─────────────────────────────────────▶ ended (why, ended_at, site, address, picture)
     ▲                                           │
     │      again (the person's "Start again")   │
     └──── live (persons = true) ◀───────────────┘
              │ end(stopped | unwatched | finished: the agent took the page | restarted | lost)
              ▼
            ended
```

- Only `life` makes a move, each as one compare-and-set on `state`
  (an ending that finds the row already `ended` changes nothing).
- A row never goes back to `persons = false`: an agent's use is always
  a new row.
- At the gateway's start every `live` row becomes `ended`, `restarted`.

## The picture (blob store)

`Blobs::under("sessions")`, the owner's folder, the session's id as the
name. JPEG bytes as the screen gave them, at most 1 MiB. At most 200 a
person: saving one more drops the oldest (their rows keep
`picture = false`). Removed with its row (chat deleted, run pruned). A
missing file reads as no picture.

## In memory (`Live`, `core/sessions.rs`)

Lost at a restart, as control is.

| What | Key | Holds |
| --- | --- | --- |
| `current` | feature, agent | the page's live session: its id, its owner, `Run(id)` or `Person`, how many windows watch it, since when none does. Replaces `used`. |
| `last` | feature, agent | the id of the last session that used the page, and whether the page was closed or used by sessionless work since. |
| `turn` | feature, agent | the async lock a start, an end and a start-again take. |
| `ended` | (one broadcast) | the id of each session as it ends, for its open windows. |
| `control` | feature, agent | unchanged: who drives. |

## Delivery and grant

- `Delivery { kind: Session, feature, key: <session id> }` on the run
  that started the session (was: the agent's id).
- `card_grants.about = "<feature>/<session id>"` for `core/live`, for
  the small card's grant and the larger window's control grant (was:
  the feature's id).

## Audit rows (the person's, by the feature's name)

| Action | When | Through |
| --- | --- | --- |
| `live.stop` | the person pressed "Stop" | written first; no stop without it |
| `live.again` | the person pressed "Start again" | `Audit::step`: attempt, then outcome |
| `live.end` | a session ended by itself (finished, unwatched, restarted, lost) | `Audit::note`, as the core's; its reason is the why |

No row holds an address or a site.
