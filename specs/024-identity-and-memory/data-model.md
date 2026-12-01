# Data model: Agents that know who they are and who they help

## Agents file (`sesh_core::Agent`, the gateway's directory)

| Field | Notes |
|---|---|
| `name` | unchanged: the agent's id |
| `display_name` | new, optional. 1 to 32 characters, one line, no control characters. Unset means `sesh`. |
| `persona` | new, optional. At most 500 characters. Unset means "A personal assistant for {owner}. Be brief and direct." |

`Agent::shown()` is the display name or `sesh`. Nothing looks an agent
up by it.

## Users file (`sesh_core::User`, the gateway's directory)

| Field | Notes |
|---|---|
| `home` | new, optional. At most 80 characters, one line. |
| `language` | new, optional. A language's name or tag, at most 40 characters ("Norwegian", "nb"). |
| `units` | new, optional: `metric` or `imperial`. Unset means metric. |
| `dates` | new, optional: `dmy`, `mdy` or `ymd`. Unset means `dmy`. |

Both files are instance configuration, written only by the `sesh`
commands, outside this repository.

## `memories` (gateway database, schema step 6)

| Column | Type | Notes |
|---|---|---|
| `profile` | `boolean NOT NULL DEFAULT false` | part of the owner's profile |

Index: `(owner) WHERE profile`.

Rules:
- At most `profile_max_facts` (20) rows and `profile_max_chars` (2,000)
  characters of `fact` per owner have `profile` set. Checked in the
  same statement that sets the mark.
- An update of a fact (a restatement) keeps the mark, unless the longer
  text no longer fits the profile's characters: the fact then leaves
  the profile and the agent is told.
- Deleting a fact frees its place.

## `page_grants` (gateway database, schema step 6)

| Column | Type | Notes |
|---|---|---|
| `page` | `text NOT NULL DEFAULT 'schedules'` | `schedules` or `memories`; a grant opens only this page |

## Gateway settings (`gateway.toml`)

| Field | Default | Notes |
|---|---|---|
| `[memory] profile_max_facts` | 20 | |
| `[memory] profile_max_chars` | 2000 | |
| `[identity] persona_max_chars` | 500 | |
| `[identity] display_name_max_chars` | 32 | |

`gateway.time_zone` (specs/022) is the block's time zone.

## In memory only

- **The identity block**: composed per turn, never stored.
- **`gw.remembered`**: a broadcast of `(agent, added | updated |
  forgotten)`; the relay counts it for the turn in progress.

## Audit rows (no fact text in any)

| Event | From |
|---|---|
| `memory.profile` (a read) | the runtime's call before each turn |
| `memory.remember`, `memory.forget` | unchanged; `remember` records whether the mark was asked for |
| `memory.page.forgotten <owner> <n>` | the person's page |
| `memory.page.profile <owner> <id> on\|off` | the person's page |
| `memory.profile.set <owner> <id> on\|off` | the operator |
| `memory.link <owner>` | the operator issuing a link |
