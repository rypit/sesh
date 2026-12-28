# Contract: times in the person's folder

What `core/chats`, `features/memory` and `features/schedule` write,
and what `folders::header` reads. Data model § Files has the table.

- A file with times has `zone: <IANA>` in its header: the zone of the
  first time written to it.
- A full moment in a header is RFC 9557:
  `started: 2026-12-27T14:11:00-05:00[America/New_York]`.
- A time on a line is `YYYY-MM-DD HH:MM ±HH:MM` or, in a file of one
  day, `HH:MM ±HH:MM`; if its zone isn't the file's, the zone's name
  follows: `09:14 +00:00 Europe/Lisbon`.
- A line is read back by its own offset alone. A line with no offset
  is not a time sesh wrote (built fresh, ADR 0043 d30) and is read as
  text.
- Day labels (folder names, file names, `(YYYY-MM-DD, …)` stamps) are
  the day in the zone the time was made in.
- A commit's author and committer times carry the owner's offset at
  that moment.
- Nothing in the folder records the person's location; a place page
  holds the place's own `point` and `zone`.

## Remembered places

`memory/places/<slug>.md` with header `name`, `also`, `summary`,
`address`, `point` (`lat,lon`, six decimals at most), `zone`; then
entries. Saved and changed by memory's page action as a person's page
is; listed in `memory/places/INDEX.md`; indexed under `place`.
