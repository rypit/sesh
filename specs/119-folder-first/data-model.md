# Data model: a folder for each person

## On the gateway's volume

```text
/var/lib/sesh/folders/<owner folder>/
├── MEMORY.md                      the long-term file
├── people/
│   ├── INDEX.md                   written by the gateway
│   └── <name>.md                  a page for a person
├── topics/
│   ├── INDEX.md                   written by the gateway
│   └── <subject>.md               a page for a subject
├── notes/
│   └── 2026-12-24.md              a note for a day
└── schedules/
    ├── <name>/
    │   ├── schedule.md            header and brief
    │   ├── state.md               what its runs keep
    │   └── log.md                 one line a run, newest first
    └── ended/<name>-<date>/       the same three files, kept
```

`<owner folder>` is `blobs::owner_folder(owner)`. Every name is a
piece `[A-Za-z0-9][A-Za-z0-9._-]{0,79}`; a page's or schedule's name is
made from what was offered by lower-casing, turning other characters
into `-` and adding `-2`, `-3` for a name already taken.

### A header

```text
---
key: value
other: one, two
---
```

Lines of `key: value` between two `---` lines at the top of a file.
Keys are lower-case words; a value is one line of text. Unknown keys
are kept as written and ignored.

### Memory files

| File | Header | Body |
|------|--------|------|
| `MEMORY.md` | none | headings and entries; limit `long_max_lines` (40), `long_max_chars` (2,000) |
| `people/<name>.md` | `name`, `summary`, `also` (other names) | entries, under headings if the writer made any |
| `topics/<subject>.md` | `title`, `summary` | the same |
| `notes/<date>.md` | none | entries with their time; sections the gateway wrote |
| `INDEX.md` | none | one line a page: its name, its summary, when it last changed; newest first |

An entry: `- text (2026-12-24, chat)`; in a note: `- 14:05 text
(chat)`. Text is 1 to `max_chars` (500) characters on one line. Where
it came from: `you`, `chat`, a source's declared words (`your
schedule`, `your job`), `operator`, `outside sesh`.

A gateway section in a note:

```text
## 12:30 Your schedule: Bike repair check
- Something changed; you were told. (sesh)
- Run summary: "Status moved to Ready for collection."
```

Every line of a section the gateway wrote ends `(sesh)` under a
heading of the form `## HH:MM <source words>: <name>`; an agent's
action refuses to touch a line under such a heading.

### A schedule's files

`schedule.md`:

| Header key | Value |
|------------|-------|
| `name` | the title the person approved, 1 to 60 characters |
| `on` | `yes` or `no` |
| `at` + `days` | one to six `HH:MM`; `every day` or day names |
| `every` | `N minutes` or `N hours`, within `min_minutes` and a week |
| `once` | `YYYY-MM-DD HH:MM`, the household's time zone |
| `ends` | `YYYY-MM-DD`, within `max_days` |
| `results` | `main chat` or the chat's name |

Exactly one of `at`, `every`, `once`. The body is either `Recipe:
<name>` or the brief under these headings, the first required:

```text
## Each time
## Keep
## A change is
## Not a finding
## Finished when
```

The parts together are at most 2,000 characters.

`state.md`: free text the run wrote, at most `state_max_chars`
(2,000). `log.md`: lines `- 2026-12-24 12:30 <outcome> · told|not told
· "<the run's note, at most 200 characters>"`, newest first, where
outcome is `nothing changed`, `changed`, `could not check`,
`finished`, or how a run ended (`failed`, `cut short`, `gave way`).

## In Postgres

### `folder_changes` (core; owner-scoped, forced RLS)

| Column | What |
|--------|------|
| `id` | |
| `owner` | |
| `path` | relative to the folder, at most 200 characters |
| `at` | |
| `origin` | `person`, `chat`, `run`, `operator`, `core`, `outside` |
| `source` | the run's source words when `origin` is `run` |
| `agent`, `run` | when an agent made it |
| `kind` | `made`, `changed`, `put_back`, `forgot`, `moved`, `removed` |
| `before`, `after` | SHA-256 of the file's text; never the text |

### `folder_versions` (core; owner-scoped, forced RLS)

| Column | What |
|--------|------|
| `change` | the `folder_changes` row this was the text before |
| `owner`, `path` | |
| `text` | the file's text before the change |

Pruned after `versions_days` (90) or beyond `versions_max` (50) a
path; all of a path's rows deleted by a forget in it. `log.md` and
`INDEX.md` keep no versions.

### `schedules` (feature; owner-scoped, forced RLS)

Gone: `request`, `recipe`. New: `folder` (the directory's name),
`approved` (SHA-256 of `schedule.md` as approved), `unread` (runs in a
row that could not check), `unread_told`, `finished_at`. Kept as a
copy from the approved text, set only when it is approved: `name`,
`trigger`, `ends_at`, `chat`. Kept as today: `agent`, `job`, `state`,
`paused_why` (gains `changed`), `ended_by` (gains `once`),
`next_run_at`, `offered_at`, `period_secs`, `extend_offered`,
`failures`, `skipped`, `last_run_at`, `last_end`, `run_now`, `rings`,
`created_at`.

### `schedule_run_ends` (feature; replaces `schedule_quiet_runs`)

`run`, `owner`, `outcome` (`nothing`, `changed`, `cannot_check`,
`finished`), `note` (at most 200 characters), `wrote_state`. Deleted
when the run's end has been handled.

### Gone

`memories`, `memory_changes`.

## Search

Kind `memory`: one item an entry (`ref`: path and a hash of the line;
title: the file's title; a field for where it came from) and one a
gateway section. Rebuilt from the files by `Folders::check` and `sesh
memory reindex`.

## States

A schedule: `active` → `paused` (by the person; after failures in a
row; `changed`: its file differs from what was approved) → `active`
(resumed; approved or put back); → `ended` (`ended_by`: the person,
the operator, the agent with a yes, its last day, `once`). On `ended`
its directory moves under `schedules/ended/`.

A run of a schedule ends once, as: one of the four stated outcomes; or
`changed` when it replied and stated none; or the way the run itself
ended.

## Settings

`[gateway.folders]` (core): `versions_days` 90, `versions_max` 50.
`memory`: `max_chars` 500, `long_max_lines` 40, `long_max_chars`
2,000, `lists_max_chars` 800, `max_entries` 2,000, the three
similarity settings as today. `schedule`: `state_max_chars` 2,000,
`log_handed` 5, `unread_tell_after` 2, and `min_minutes`,
`max_per_owner`, `max_days`, `pause_after` as today.
