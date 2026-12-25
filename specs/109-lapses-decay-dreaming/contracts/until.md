# Contract: until days

## `memory.remember`, one more argument

- `until` (optional): `YYYY-MM-DD`, today to `until_max_days` ahead in
  the owner's zone; only with `about` naming a person's page, a subject
  page or the long-term file.
- Refused with fixed words: `until_bad` ("The until day must be a date
  from today to a year ahead."); `until_not_here` ("An until day goes
  on a page or the long-term file, not the day's note."); in a
  background run, `until_not_here` too.

## The stamp

```text
- Mom staying with us (2026-12-20, chat, until 2026-12-28)
```

The reader takes `until <date>` as the stamp's last field. An agent's
text ending in anything stamp-shaped, this field included, is taken off
before it is written (specs/119 FR-010).

## At use

- From the day after `until`, where it stands (a page or the long-term
  file): not in the pre-turn notes, not in `memory.recall`, not in any
  `library.search` result.
- `memory.read` shows the line with ` (lapsed)` after its stamp.

## The sweep

Memory's housekeeping, once a day per owner. Each lapsed entry leaves
its file and is added to the note of the day its stamp names, with its
stamp and `ended <date>` as the stamp's last field:

```text
- Staying with us (2026-12-20, chat, until 2026-12-28, ended 2026-12-29)
```

The note's path is the store's (specs/122 puts notes under year and
month folders); the note is made if missing; a line it already holds is
not added twice. All the night's moves are one commit by sesh, place
`sweep`, message in the core's fixed words; search updated in the same
change; audit `memory.sweep` with a count and the files' path digests.
The person puts the versions back (`memory.put_back`), saves again, or
forgets the ended line (`memory.forget`).

## An ended line

A memory item with `ended` and `dated_at` = the stamp's day. Search and
recall show it as past, `said Dec 20, ended Dec 29`; it is never given
as current before a turn, and it decays as memory does. An agent's text
ending in `ended <date>` is stamp-shaped and taken off.
