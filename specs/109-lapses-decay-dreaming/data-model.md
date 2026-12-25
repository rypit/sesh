# Data model: until days, decay and dreaming

## Entry (specs/119), one more stamp field

| Field | Rule |
| --- | --- |
| `Entry.until` | optional local date in the stamp's last field; today to today + `until_max_days` (366); only on a person's page, a subject page or the long-term file; written by the gateway from `memory.remember`'s `until` |
| `Entry.lapsed` | derived: `until` is before today in the owner's zone |
| `Entry.ended` | the stamp's field `ended <date>` (the day after `until`) on a line the sweep moved into a day's note; written only by the sweep |

Transitions: saved on a page or the long-term file (with until) →
lapsed (skipped where it stands) → moved (one commit by sesh, place
`sweep`, into the note of the day its stamp names, wherever daily notes
live, marked ended; found as past) → put back by the person, saved
again with a new until or none, or forgotten (specs/119).

```text
memory/people/mom.md, before:   - Staying with us (2026-12-20, chat, until 2026-12-28)
day's note for 2026-12-20, after: - Staying with us (2026-12-20, chat, until 2026-12-28, ended 2026-12-29)
```

## Index item, one more field

| Field | Rule |
| --- | --- |
| `IndexItem.dated_at` | seconds; the feature's date for the item (an entry's stamp day; a run section's or log line's time; another file's last change; a kept file's keeping); else the put's time |
| `Kind.half_life` | days, 1 to 3,650, or none; declared per label, set by the operator within bounds |
| `Search.decay_floor` | 0.1 to 1.0, default 0.3 |

Weight: `max(decay_floor, 0.5 ^ (max(0, now − dated_at) / half_life))`.

## Dream (memory's runs, owner-scoped)

| Field | Rule |
| --- | --- |
| `DreamSeen.folder_at`, `DreamSeen.jobs_at` | newest change times seen by the last dream |
| `Dream.agent` | the agent that ran the owner's latest chat, if it keeps memory; read from the core's run record when the dream is due |
| `Suggestion.action` | `memory.remember` (page only), `job.start` or `schedule.propose` |
| `Suggestion.why` | the agent's words, 1 to 140 characters |
| `Suggestion.state` | listed → made, declined, expired or skipped (the core's list row) |
| `DreamDeclined.digest` | SHA-256 of action and normalized arguments, `why` left out |
| `DreamDeclined.until` | kept `dream_declined_days` (90) |

At most `dream_max_entries` (5) and `dream_max_tasks` (3) a dream.

## Settings

| Key | Default | Bounds | Where |
| --- | --- | --- | --- |
| `until_max_days` | 366 | 1 to 3,650 | memory |
| `half_life.<kind>` | memory 180, memory-other 180, run 60, schedule-log 30, schedule-other 180, file 365; others none | 1 to 3,650 or none | `[gateway.search.half_life]` |
| `decay_floor` | 0.3 | 0.1 to 1.0 | `[gateway.search]` |
| `dream_ahead_days` | 14 | 1 to 60 | dream |
| `dream_max_entries` | 5 | 0 to 20 | dream |
| `dream_max_tasks` | 3 | 0 to 10 | dream |
| `dream_card_days` | 7 | 1 to 30 | dream |
| `dream_declined_days` | 90 | 7 to 365 | dream |

## Audit rows

A sweep: `memory.sweep` by sesh, a file's path digest and the count.
A dream: its run's start and end, ids only; its calls are in the run's
record. Never words.
