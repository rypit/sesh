# Data model: a folder for each person

## On the gateway's volume

```text
/var/lib/sesh/folders/<owner folder>/     one person's folder, a git repository
├── .git/                          its history; written by sesh, one commit a change
├── memory/
│   ├── MEMORY.md                  the long-term file
│   ├── people/
│   │   ├── INDEX.md               written by the gateway
│   │   └── <name>.md              a page for a person
│   ├── subjects/
│   │   ├── INDEX.md               written by the gateway
│   │   └── <subject>.md           a page for a subject
│   └── daily-notes/
│       └── 2026-12-24.md          a note for a day
├── schedules/
│   ├── <name>/
│   │   ├── schedule.md            header and brief
│   │   ├── state.md               what its runs keep
│   │   └── log.md                 one line a run, newest first
│   └── ended/<name>-<date>/       the same three files, kept
└── skills/
    └── <name>.md                  a plan the person saved
```

`<owner folder>` is `blobs::owner_folder(owner)`. A path is relative
to the folder, at most five pieces, each `[A-Za-z0-9][A-Za-z0-9._-]{0,79}`;
no piece starts with a dot, so `.git` is never a path. A page's or
schedule's name is made from what was offered by lower-casing, turning
other characters into `-` and adding `-2`, `-3` for a name already
taken. The top level is left free for what later specs bring
(`files/`, `topics/`).

### The history

One branch of first-parent commits; no merge, no reflog, no remote,
never rewritten. A commit: author `sesh`, the change's own time, and a
message of fixed words, `<kind>, from <origin>`, for example `changed,
from chat` or `made, from your schedule`. Never a file's text, never a
path. A file's **version** is its git blob id (40 hex digits).

### A header

```text
---
key: value
other: text on one line
---
```

Lines of `key: value` between two `---` lines at the top of a file.
Keys are lower-case words; a value is one line of text. In a memory
page unknown keys are kept as written and ignored; in a schedule's
file an unknown key, or a repeated one other than `when`, is a file
that does not read.

### Memory files

| File | Header | Body |
|------|--------|------|
| `memory/MEMORY.md` | none | headings and entries; limit `long_max_words` (300) |
| `memory/people/<name>.md` | `name`, `summary`, `also` (other names) | entries, under headings if the writer made any |
| `memory/subjects/<subject>.md` | `title`, `summary` | the same |
| `memory/daily-notes/<date>.md` | none | entries with their time; sections the gateway wrote |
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

```text
---
name: Bike repair check
when: *-*-* 08,12,16,20:00
tz: America/New_York
---
## Each time
Read the repair shop's status page for the bike.
## Keep
The status line and the date beside it.
```

| Header key | Value |
|------------|-------|
| `name` | the title the person approved, 1 to 60 characters |
| `when` | a line of systemd's calendar format, naming no time zone; one to six such lines, each its own `when:`; the schedule runs at every time any of them names, a time two name once; the times over all the lines no closer together than `min_minutes`; lines with one time each only make a one-off |
| `tz` | an IANA time zone; the household's (`gateway.time_zone`) when the schedule is made |

Exactly these three keys: `name` and `tz` once, `when` one to six
times. For times one line cannot hold together:

```text
when: 05:30
when: 09:45
when: 12,15:00
when: 18:12
```

The body is either `Skill:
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

### A skill's file

`skills/<slug>.md`, the slug made from the name; one name once a
person; at most `skills` (30) a person.

| Part | Rule |
|------|------|
| header | exactly `name:`, the person's, 1 to 60 characters |
| request | the text between the header and the last `## Steps` line, 1 to 2,000 characters |
| a step | `<n>. <kind>: <title>` (numbered from 1, no gap; kind one of `find`, `do`, `ask`, `wait`, `write`; title at most 60 characters), then one line of what it is for (at most 200), then any of `question:` (at most 300), `hours:` (1 to 168), `tool:`, `args:` (one line of JSON), each once, indented three spaces |

Two to `steps` steps (7 unless the operator changes it; 12 at most),
checked by `plan::shape` at every use, as a plan is today. Anything
else in the file makes it no plan.

## In Postgres

### `folder_changes` (core; owner-scoped, forced RLS)

| Column | What |
|--------|------|
| `id` | |
| `owner` | |
| `feature` | whose place the file is in |
| `path_digest` | a digest of the relative path; never the path |
| `from_version`, `to_version` | git blob ids; none for a file made or removed |
| `commit` | the commit that holds the change, once written |
| `kind` | `made`, `changed`, `put_back`, `forgot`, `moved`, `removed`, `logged` |
| `origin` | `person`, `chat`, `run`, `operator`, `core`, `outside` |
| `source` | the run's source words when `origin` is `run` |
| `agent`, `run` | when an agent made it |
| `state` | `started`, `settled`, `failed` |
| `started_at`, `settled_at` | |

A started row is committed before the disk is touched; it is settled
in the action's transaction, or by recovery. A file's history is its
settled rows by `path_digest`, newest first; the text of a version is
read from git. Never a file's text and never a path.

### `schedules` (feature; owner-scoped, forced RLS)

Gone: `request`, `recipe`, `trigger`. New: `folder` (the directory's
name), `approved` (the version of `schedule.md` as approved),
`when_lines` and `tz` (a copy from the approved version, set only when
it is approved), `unread` (runs in a row that could not check),
`unread_told`, `finished_at`. Kept as today, the person's choices and
the running state: `name`, `ends_at`, `chat`, `rings`, `agent`, `job`,
`state`, `paused_why` (gains `changed`), `ended_by` (gains `once`),
`next_run_at`, `offered_at`, `period_secs`, `extend_offered`,
`failures`, `skipped`, `last_run_at`, `last_end`, `run_now`,
`created_at`.

`paused_why` loses `recipe_gone` and gains `skill` (its skill is
gone, does not read as a plan, or is not at its approved version).

### `job_skill_counts` (feature; replaces `job_recipes`)

`owner`, `path_digest` (of `skills/<slug>.md`; never the path or the
name), `approved` (the version the person last made or approved),
`used`, `proven`, `fails`, `made_at`. Deleted when the skill is
removed. `jobs.recipe` becomes `jobs.skill`, the path's digest, kept
when the skill is removed so a job's card can still say it came from
a saved plan.

### `schedule_run_ends` (feature; replaces `schedule_quiet_runs`)

`run`, `owner`, `outcome` (`nothing`, `changed`, `cannot_check`,
`finished`), `note` (at most 200 characters), `wrote_state`. Deleted
when the run's end has been handled.

### Gone

`memories`, `memory_changes`, `job_recipes`.

## Search

Kind `memory`: one item an entry (`ref`: path and a hash of the line;
title: the file's title; a field for where it came from) and one a
gateway section. Rebuilt from the files by `Folders::check` and `sesh
memory reindex`. A forget removes the entry's item with its change.

## States

A change to a folder: `started` → `settled` (the file is at its new
version, the commit is written, search and audit are in step) or
`failed` (the file is still at its old version).

A schedule: `active` → `paused` (by the person; after failures in a
row; `changed`: its file is not at the approved version) → `active`
(resumed; approved or put back); → `ended` (`ended_by`: the person,
the operator, the agent with a yes, its last day, `once`). On `ended`
its directory moves under `schedules/ended/`.

A run of a schedule ends once, as: one of the four stated outcomes; or
`changed` when it replied and stated none; or the way the run itself
ended.

## Settings

The folders root is `SESH_FOLDERS_DIR` (default
`/var/lib/sesh/folders`); the store has no setting of its own.
`memory`: `max_chars` 500, `long_max_words` 300, `lists_max_chars`
800, `max_entries` 2,000, the three similarity settings as today.
`schedule`: `state_max_chars` 2,000, `log_handed` 5,
`unread_tell_after` 2, and `min_minutes`, `max_per_owner`, `max_days`,
`pause_after` as today. `job`: `skills` 30 (today's `recipes`,
renamed), and `steps` as today.
