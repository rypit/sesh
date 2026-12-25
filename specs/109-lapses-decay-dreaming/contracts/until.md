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

- From the day after `until`: not in the pre-turn notes, not in
  `memory.recall`, not in any `library.search` result.
- `memory.read` shows the line with ` (lapsed)` after its stamp.

## The sweep

Memory's housekeeping, once a day per owner: one commit per memory file
with lapsed entries, by sesh, place `sweep`, message in the core's fixed
words; search updated in the same change; audit `memory.sweep` with the
path digest and a count. The person puts it back from the file's
history (`memory.put_back`), or saves again.
