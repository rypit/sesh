# 0118. Each time keeps its zone, and each person has one

- **Status**: Proposed
- **Date**: 2026-12-27
- **Feature**: specs/124-zoned-times
- **Supersedes / Amends**: supersedes specs/022 research R8's
  `[gateway] time_zone`, the one zone for the whole install; amends ADR
  0113 (how a time is written in the person's folder, and memory's
  remembered places beside people and subjects) and ADR 0117 (times on
  `/api` carry their zone; the page sends its zone and, when allowed,
  its location)

## Context

sesh had one zone for the whole install, set in `sesh.toml` and UTC when
unset. It kept about sixty moments in the database as whole seconds with
no zone, and wrote the times in a person's folder (chat headings, daily
notes, schedule logs) as wall-clock text in that one zone, reading them
back in whatever zone was set at the time. A person who travels, two
people in two zones, a change of the setting or the hour a clock goes
back each turned a kept time into the wrong moment. With sesh's own
chat app showing every time in the browser's zone, the owner asked on
2026-12-26: "We can keep time zones in all our timestamps in sesh.
Setting a zone isn't important then in the toml file, right?", and on
2026-12-27 that the chat app also ask for the person's location, kept
by default, and that sesh remember the places a person names.

## Decision

1. **A time is a moment with its zone.** `sesh_core::time::At` holds the
   moment, its offset then, and the zone's IANA name, written as RFC
   9557 (`2026-12-27T14:11:00-05:00[America/New_York]`). Code that only
   compares moments keeps whole seconds; an `At` is made where a time is
   written for someone to read (R1).
2. **The database fills each zone, in one place.** Every time column has
   a `_zone` sibling. `Conn::begin` sets `sesh.zone` to the owner's zone
   with `sesh.owner`; one trigger, `sesh_times_zone()`, fills the zone
   of every time a statement sets and leaves without one. With no owner
   it is UTC: the core's own, the sweeper's, the operator's and the
   audit log's times (R2).
3. **The folder's files say their zone.** A file with times names its
   zone in its header; each time on a line carries its offset, and its
   zone's name where it differs; a time is read back by its own offset
   only. Day labels are the day where the time was made. Commits carry
   the owner's offset (R3, R13).
4. **Each person has a zone: the one their browser last sent.** Every
   `/api` request carries `X-Sesh-Zone`; a name both jiff and Postgres
   know becomes the person's zone in `whereabouts`, the core's row for
   them. Work with no page open uses it; UTC, said as such, until one is
   given. Only the person's page or the operator (`sesh user set
   --zone`) sets it, never an agent (R4, R5).
5. **A schedule keeps the zone it was made in**, and its log, ending
   day and words are in that zone (R11). Quiet hours follow the person.
6. **The last known location is kept, theirs alone.** The page asks the
   browser for it while open, on by default, with a switch and Clear in
   Account. One point is kept in `whereabouts`, never in the folder and
   with no history. Only a feature that declares `Reaches::location`
   (weather, places, directions) reads it, through `cx.whereabouts()`;
   it leaves sesh only in those features' requests and in one reverse
   lookup at the map service already used, which names the town; the
   agent's `Now:` line names the town, never the point. No audit row,
   log line or effect holds a point (R6, R7).
7. **Remembered places are memory's pages** under `memory/places/`,
   beside people and subjects, found as people are; no core lookup by
   place name (R8).
8. **Outside times keep their zone or say they have none** (R9).
9. **`[gateway] time_zone` is gone**, and a `sesh.toml` that names it is
   refused (R10).

## Threat model

A person's location is new household data in the gateway's store. Who
may read it: the person's own page and the features that declare it,
for that owner only (row-level security; negative tests for another
owner, an agent argument and an undeclared feature). Where it may go:
the weather and map services the constitution already names, for a
question or the town's name. What is kept: one point and the town, no
history; off or Clear removes them; the encrypted backup holds that one
point. A town's name comes from outside and is shown only as text.

## Consequences

- An operator has no zone to set; `sesh user list` shows each person's
  zone and where it came from.
- Postgres's tz data and jiff's both judge a zone name; a name only one
  of them knows is not taken.
- The database computes the offset kept beside each moment; the folder's
  files, written by the gateway, use jiff's.

## Alternatives considered

- `timestamptz` pairs written by every query: the same result, with
  every writer and bind type changed (about 1,100 places).
- One zone per row: two times in a row can be made either side of a
  zone change.
- The zone from the location: the browser already knows the zone, and
  turning location off must leave the zone working.
- A history of locations, or the location in the folder: a trail of
  where the person was, which the owner didn't ask for.
- A core question "which place is called X" answered by memory: the
  pattern the owner called "a code smell" for contacts (ADR 0084).
