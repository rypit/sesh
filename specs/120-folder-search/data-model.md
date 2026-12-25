# Data model: search across each person's folder

No table changes. The index's two tables (`index_items`,
`index_passages`) hold the new kinds as they hold `memory` and `file`;
an item's `kind` column takes the new ids (research R2). The folder's
files are unchanged.

## A kind (code, `core/declare.rs` / `core/index/`)

```text
Kind {
  id:    &'static str,                          // lower-case letters and '-', unique
  ttl:   Option<u64>,                           // as today
  read:  Option<fn(&str, usize) -> String>,     // as today
  group: Option<&'static str>,                  // new: a name a search may give for several kinds
  about: Option<fn(&str, &str, &Value) -> Value>, // new: where a hit is, in words
}
```

A group is lower-case letters and `-`, and no kind's id.

## Items, by kind

| Kind | Ref | Title | Body | Fields |
|------|-----|-------|------|--------|
| `memory` | `<file key>:<digest>` | page's name (person, subject), else empty | the entry's text | `{"run": id or null}` |
| `run` | `<note key>:r:<digest of section>` | heading after the time | the section's lines | `{"minute": n}` |
| `memory-other` | its path | file name | its text | `{}` |
| `schedule-brief` | its directory | the schedule's name | brief under headings, or `Skill: <name>`; as written if it doesn't read | `{"ended": bool}` |
| `schedule-state` | `<dir>state.md` | the schedule's name | the state | `{"ended": bool}` |
| `schedule-log` | `<dir>log.md:<digest of line>` | the schedule's name | the line | `{"ended": bool}` |
| `schedule-other` | its path | file name | its text | `{}` |
| `skill` | its path | the skill's name | request and steps; as written if it doesn't read | `{}` |
| `skill-other` | its path | file name | its text | `{}` |

Never an item: `memory/people/INDEX.md`, `memory/subjects/INDEX.md`,
anything under `.git/`.

## `about`, by kind

| Kind | `about` |
|------|---------|
| `memory` | `{"page": "long-term"}`, `{"person": <title>}`, `{"subject": <title>}` or `{"day": "YYYY-MM-DD"}`, each with `"file"`, the name `memory.read` takes |
| `run` | `{"run": <title>, "day": "YYYY-MM-DD", "time": "HH:MM", "file": <note's name>}` |
| `schedule-*` | `{"schedule": <title>, "ended": bool}` (the agent finds its id with `schedule.list`) |
| `skill` | `{"skill": <title>}` |
| `*-other` | `{"file": <path>}` |

## Lifecycle

An item is put when its file (or line, or section) appears or changes,
in the change that writes it, and removed in the change that removes
it. A schedule that ends moves under `schedules/ended/`: its items move
with it (old refs removed, new put) and carry `ended: true`. A rebuild
puts what the files hold and removes what no file stands behind, for
each of the feature's kinds.
