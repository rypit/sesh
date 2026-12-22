# Contract: the folder

## Layout

```text
<digest>/            one person's volume, mounted at /folders/<digest>
  .git/              history of the text folders (loose objects, no reflog)
  memory/
    profile.md       loaded every turn, <= profile_max_words (300) words
    index.md         one line per other memory file, <= index_max_lines (100)
    people/<name>.md
    <subject>.md
  files/             specs/106's bytes, one file per file id; outside git
  plans/<job id>.md  written by the gateway from the job's record
  skills/<name>.md   a saved plan
  schedules/<name>.md
  topics/<slug>/     the same shape, one level (contracts/topics.md)
```

`<digest>` is `core/blobs.rs`'s `owner_folder` (the first 32 hex digits
of the SHA-256 of the owner's id). No path names the owner.

## Paths

- Relative to one top folder the action allows (`memory/`, `skills/`,
  `schedules/`; `plans/` and `files/` only to the core).
- Segments of `[a-z0-9_-]{1,48}`, at most four, the last ending `.md`;
  `index.md` and `profile.md` only at `memory/`'s top.
- No `..`, no absolute path, no link followed; checked before the disk.

## Versions

- A text file's version is its git blob id (40 hex digits).
- An edit names the version it read; a stale one is refused with the
  current text and version.
- One commit per change. Its message is fixed text written by the core:
  `<action> by <who> in <place>`; never the file's text, never a path.

## A schedule file

```text
---
when: Mon..Fri 07:00       # systemd calendar; or watch: <page id>; or 2026-12-24 09:00 once
tz: America/New_York
run: skill rental-deal-scan # or no run: the body is the request
---
Post only if a deal passes.
```

Front matter is plain `key: value` lines, not YAML, read by the core's
own parser of exactly these keys; anything else is a parse
failure that pauses the schedule.

## A plan file

Written by the gateway only: the job's title, then each step with its
kind, its mark (to do, running, done, stuck, skipped) and its proof's
kind, ending with Final Review. Never an agent's result text beyond the
step's title.
