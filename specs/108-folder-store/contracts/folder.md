# Contract: the folder

## Layout

```text
<digest>/            one person's volume, mounted at /folders/<digest>
  .git/              history of the text folders (loose objects, no reflog)
  memory/
    profile.md       loaded every turn, <= profile_max_words (300) words
    people/<name>.md
    <subject>.md
  files/             specs/106's bytes, one file per file id; outside git
  skills/<name>.md   a saved plan
  schedules/<name>.md
  topics/<slug>/     one a chat name (contracts/topics.md)
    memory/          the topic's notes; no profile.md
```

`<digest>` is `core/blobs.rs`'s `owner_folder` (the first 32 hex digits
of the SHA-256 of the owner's id). No path names the owner.

## Paths

- Relative to one top folder the action allows (`memory/`, `skills/`,
  `schedules/`; `files/` only to the core).
- Segments of `[a-z0-9_-]{1,48}`, at most four, the last ending `.md`;
  `profile.md` only at `memory/`'s top.
- No `..`, no absolute path, no link followed; checked before the disk.

## Versions

- A text file's version is its git blob id (40 hex digits).
- An edit names the version it read; a stale one is refused with the
  current text and version.
- One commit per change. Its message is fixed text written by the core:
  `<action> by <who> in <place>`; never the file's text, never a path.

## A skill file

```text
---
name: Saturday hike
---
Plan Saturday's hike: check the weather and the ferry, and ask me which trail.

## Steps

1. find: Check the weather
   Saturday's forecast for the hills
2. ask: Choose the trail
   You pick between the two
   question: Which trail: the ridge or the lake?
3. wait: Wait for the forecast
   Friday evening's is the one that counts
   hours: 20
4. do: Put it on the calendar
   Saturday's hike, on the family calendar
   tool: google_calendar_add
```

- Front matter: exactly `name:` (1 to 60 characters, the person's).
- The body up to the last line `## Steps`: the request (1 to 2,000
  characters).
- Steps, numbered from 1 with no gap: `<n>. <kind>: <title>`, then one
  line of what it is for, then any of `question:`, `hours:`, `tool:`,
  `args:` (one line of JSON), each once, indented three spaces.
- The file is `skills/<slug>.md`, the slug made from the name by the
  core (`paths::slug`). Read only by `features/job/skill.rs`; anything
  else in the file makes it no plan, and it starts nothing.
- Text an agent wrote: checked as any plan at each use, never trusted.

## A schedule file

```text
---
name: Weekend market list
when: Fri 07:30            # systemd calendar, in tz; 2026-12-24 09:00 runs once
tz: Europe/Oslo
---
Look at the farmers' market page and tell me which stalls are there this weekend.
```

(The comment is this contract's; a file has none.)

- Front matter: `name` (1 to 60 characters), `when` and `tz`, always;
  `watch: <a public page's address>` or `run: skill <slug>`, optionally.
  Plain `key: value` lines, not YAML, each key once, read by
  `features/schedule/file.rs`; anything else is a parse failure.
- The body is the request (1 to 2,000 characters). With `run:` there is
  no body; without it there must be one.
- With `watch:`, each time of `when` is a look at the page; a run starts
  only when its text changed.
- `when` names no time zone; its times may not come closer together
  than the operator's `min_minutes`.
- The file is `schedules/<slug>.md`, the slug made from the name. The
  schedule's row keeps the version the person approved and fires no
  other. Cancelled, ended or fired for its only time, the file is
  removed; history keeps what it said.

No `plans/`: a job's plan stays in its record (owner, 2026-12-22).
