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
| `DreamFile.path` | `memory/dreams/<year>/<month>/<date>.md` in the owner's folder; written only by sesh (place `dreams`), one commit a write |
| `DreamFile.seen` | the folder's newest commit and the jobs' newest change the dream saw; the next night's `due` compares with it |
| `Dream.agent` | the agent that ran the owner's latest chat, if it keeps memory; read from the core's run record when the dream is due |
| `Suggestion.action` | `memory.remember` (a person's or any subject's page, or the long-term file), `job.start` or `schedule.propose` |
| `Suggestion.replaces` | for an entry that restates one already in memory, the entry it replaces, shown as the lines that differ |
| `Suggestion.why` | the agent's words, 1 to 140 characters |
| `Suggestion.state` | listed → made, declined, expired or skipped, with the day; the core's list row while the card is live, and the row's line in the dream file always. A page entry: made by the dream → removed or changed by the person (marked at the folder check, held back 90 days) |
| `Suggestion.key` | first 12 hex digits of SHA-256 of action and normalized arguments, `why` left out; on the row's line |

A dream file:

```text
# Dream, 2026-12-26
seen: folder 4f2a9c1e0b7d, jobs 2026-12-25T18:02Z

- Schedule: the rental listing scan, Fridays at 07:00. Declined 2026-12-26. key 9b1e04c7a2f3
  why: "Asked by hand three Fridays running"
- Entry on the plumber's page: coming Tuesday. Made 2026-12-26. key 51d8e2a90c64
  why: "Said in Tuesday's chat, never saved"
```

Rows declined or expired in the files of the last
`dream_declined_days` (90) are held back. No table.

At most `dream_max_entries` (5) and `dream_max_tasks` (3) a dream.

## Settings

| Key | Default | Bounds | Where |
| --- | --- | --- | --- |
| `until_max_days` | 366 | 1 to 3,650 | memory |
| `half_life.<kind>` | memory 180, memory-other 180, run 60, schedule-log 30, schedule-other 180, file 365; others none | 1 to 3,650 or none | `[gateway.search.half_life]` |
| `decay_floor` | 0.3 | 0.1 to 1.0 | `[gateway.search]` |
| `dream_ahead_days` | 14 | 1 to 60 | dream |
| `dream_dates_days` | 30 | 1 to 60 | dream |
| `dream_every_days` | 7 | 1 to 30 | dream |
| `dream_forgot_similarity` | 0.85 | 0.5 to 1.0 | dream |
| `dream_guide_chars` | 2,000 | 200 to 8,000 | dream |
| `dream_entries`, `dream_jobs`, `dream_schedules`, `dream_dates` | on | on or off, per person (memory card) | dream |

A forgotten mark (index kind `forgotten`, hidden, `ttl` 90 days): the
file, the day, `HMAC-SHA-256(owner key, normalized words)`, the meaning
vector. No words. Never searched or given; matched only in a dream's
run; dropped by `forget_all`.

The dreaming file, `memory/dreaming.md`: the person's words, written by
the person or by their agent in chat on their yes; given whole to every
dream.
| `dream_max_entries` | 5 | 0 to 20 | dream |
| `dream_max_tasks` | 3 | 0 to 10 | dream |
| `dream_card_days` | 7 | 1 to 30 | dream |
| `dream_declined_days` | 90 | 7 to 365 | dream |

## Audit rows

A sweep: `memory.sweep` by sesh, a file's path digest and the count.
A dream: its run's start and end, ids only; its calls are in the run's
record. Never words.
