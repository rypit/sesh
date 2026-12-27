# Research: Every time sesh keeps carries its own zone

Each decision answers one question the spec left to the plan. The
inventory of where sesh keeps a time today is in the spec's input; the
lines below cite the code it was taken from (main at 32cb117).

## R1. How a time is held in the code

- **Decision**: one type, `sesh_core::time::At`, a moment with the zone
  it was made in: jiff's `Timestamp`, the offset in seconds at that
  moment, and the zone's IANA name (or `UTC`). It is written and read as
  RFC 9557 text, `2026-12-27T14:11:00-05:00[America/New_York]`, which
  jiff's `Zoned` already prints and parses. `Clock::now()`
  (`core/kernel/mod.rs:211-251`) returns a `jiff::Timestamp`; the moment
  becomes an `At` only through `Kernel::at(owner)` / `cx.now()`, which
  takes the owner's zone (R4), or `At::utc` for the core's and the
  operator's own times (FR-002). Nothing outside `sesh_core::time`
  builds an `At` from a bare number.
- **Rationale**: the offset kept with the moment makes the wall-clock
  time it was written with exact even after a tz database update; the
  name lets a later time in the same row or file be compared with it;
  RFC 9557 is the one text form that carries both and that jiff, Postgres
  (by its offset) and a reader can all read.
- **Alternatives**: `jiff::Zoned` everywhere (it re-derives the offset
  from today's tz database, so an old wall-clock time could shift after
  an update); plain RFC 3339 with an offset (loses the name, so "same
  zone as the file" can't be checked); seconds plus a zone name only
  (the same tz-update shift as `Zoned`).

## R2. How a time is kept in Postgres

- **Decision**: every time column becomes a pair: `<name> timestamptz`
  (the moment) and `<name>_zone text` holding the RFC 9557 suffix
  (`-05:00[America/New_York]`), both NOT NULL or both nullable together
  under one CHECK. Ordering, ranges and expiry keep using the
  `timestamptz` alone. `audit.at` gets its `at_zone`. The roles sesh's
  gateway and CLI log in as get `SET timezone = 'UTC'`
  (`deploy/postgres/gateway.sql`), so a text cast without a zone can't
  depend on the image (FR-024).
- **Rationale**: two plain columns need no custom type in
  `tokio-postgres`, keep every existing index and comparison working
  on the moment, and let a check over `information_schema` prove that
  every `timestamptz` has its zone beside it (FR-025).
- **Alternatives**: a composite type `(at, offset, zone)` (needs
  `postgres-types`' derive and expression indexes everywhere); one RFC
  9557 `text` column (can't be ordered or indexed without a cast, which
  Postgres treats as only stable, so no generated column); one zone per
  row (two times in a row can be made either side of a zone change).

## R3. How a time is written in the person's folder

- **Decision**: a file that holds times names its zone once in its
  header (`zone: America/New_York`, the zone of the first time written
  to it); a full moment in a header is RFC 9557 (`started:
  2026-12-27T14:11:00-05:00[America/New_York]`); a time on a line is
  the wall clock followed by its offset (`## You · 2026-12-27 14:11
  -05:00`, `- 14:11 -05:00 text`). A line whose zone differs from the
  file's adds the zone's name (`14:11 +00:00 Europe/Lisbon`). A day
  label (a chat's folder, a daily note's name, a memory entry's
  `(2026-12-27, …)`, an ended schedule's folder) is the day in the
  zone it was made in (FR-005). Reading a line back takes its own
  offset, never the person's zone (FR-003), so `chats::moment`
  (`core/chats/mod.rs:71`) and its kind stop taking a zone at all.
- **Rationale**: the owner's files are read by him and by small
  models: one name per file and a short offset per line keep each
  time exact (the repeated hour included) without writing the full
  RFC 9557 text forty times a page (FR-004).
- **Alternatives**: RFC 9557 on every line (exact, but long and noisy
  in a chat file); the header's zone only (ambiguous in the repeated
  hour and after travel).

## R4. Where each person's zone and location are kept

- **Decision**: a core table `whereabouts`, one row per owner, under
  the same forced row-level security as every owner's row: `zone` (an
  IANA name or null for never given), `zone_from` (`page` or
  `operator`), `zone_set` (`At`), and the last known location:
  `lat`, `lon`, `accuracy_m`, `town`, `taken` (`At`), `location_on`
  (true by default). One module, `core/whereabouts.rs`, reads and
  writes it; `Kernel::zone(owner)` replaces `Kernel::zone()` and
  `Cx::time_zone()` (`core/kernel/mod.rs:718`, `core/cx.rs:690`). It is
  not in the person's folder: every change there is a commit, and the
  folder's history would become a trail of where they were (FR-029,
  FR-039).
- **Rationale**: the zone and the location change often and must not
  leave history; the core already keeps each person's sign-ins and
  notification choices the same way.
- **Alternatives**: the users file (`sesh-core`, the operator's file,
  written by `sesh user set`, not by a page); the person's folder
  (history, above); a field on each sign-in (a person's zone, not a
  device's, is what work with no page open needs, FR-011).

## R5. How the page gives its zone and location

- **Decision**: every `/api` request carries `X-Sesh-Zone:
  <Intl.DateTimeFormat().resolvedOptions().timeZone>`. The gateway
  checks the name against jiff's bundled tz database, and on a known
  name that differs from the row writes it (one write, audited as a
  step with no content). The page asks `navigator.geolocation`
  (`watchPosition`, no high-accuracy flag) when it opens, unless the
  person turned location off; it posts `POST /api/whereabouts {lat,
  lon, accuracy}` when the point moved more than 100 m or ten minutes
  passed, and never while hidden. The browser asks the person once;
  a refusal (`PERMISSION_DENIED`) is remembered by the browser and the
  page stops asking (FR-027).
- **Rationale**: a header on every request is the cheapest way to keep
  the zone current (spec 123's page already adds `X-Sesh-Page`); the
  location needs its own route because it is asked of the person and
  can be turned off.
- **Alternatives**: zone only at sign-in (stale after travel); deriving
  the zone from the location (the browser already knows the zone, and
  turning location off must leave the zone working).

## R6. What the agent is told

- **Decision**: the `Now:` line (`sesh-core/src/identity.rs:47,
  128-138`) becomes `Now: Sunday 27 December 2026, 14:11
  (America/New_York, UTC-05:00), in Lisbon.`; with a location older
  than an hour, `in Lisbon as of 3 hours ago`; with no zone given,
  `(UTC; no zone given yet)`; with location off or none, no town. The
  town comes from a reverse lookup (`/reverse` at the same Nominatim
  component the `geocode` seam already reaches, `core/seams/geocode.rs`,
  one request a second, ADR 0094) made only when a new location is
  more than a kilometre from the last named one. The point itself
  never goes in the line (FR-030).
- **Rationale**: the town is what lets a small model answer "is it
  late?" or "what's open now" without a tool call; the point is not
  needed for that and would sit in every turn's text.
- **Alternatives**: no town (the owner chose it); the point in the line
  (more than the agent needs).

## R7. Which features use the location

- **Decision**: a feature declares that it uses the person's location
  (`Reaches::location`), and only such a feature gets
  `cx.whereabouts()`, which hands back the point, its accuracy and its
  age for the owner, never another's. `weather`, `places` and
  `directions` declare it; their actions take the point when their
  place argument is empty. The conformance walk checks that a feature
  that doesn't declare it is refused, and that no audit row, log line
  or effect carries a point (FR-033).
- **Rationale**: the same shape as every other narrowed handle; the
  declaration is what lets a check list who reads a location.
- **Alternatives**: any feature may read it (fails FR-033); the agent
  passes the point as an argument (the model would then carry it in
  text, and could make one up, FR-034).

## R8. How a remembered place is found

- **Decision**: remembered places are memory's own pages,
  `memory/places/<slug>.md`, beside `people/` and `subjects/`
  (`features/memory/src/store.rs:17-18`), with header fields `name`,
  `also`, `summary`, `address`, `point` (`lat,lon`) and `zone`, written
  by memory's existing page action under the rule people pages follow,
  and indexed by the library as a place kind (FR-040). The agent finds
  one through library search or memory's read, and passes its address
  or point to weather, places, directions or the calendar, with its
  zone to the calendar (FR-038). No core lookup by place name is added.
- **Rationale**: the owner called the core's one-purpose contacts
  question (`cx.known`, ADR 0084) "a code smell" on 2026-12-23 and asked
  for its general form as a follow-up; a second such question for
  places would repeat it. The agent already searches memory for people.
- **Alternatives**: a core question "which place is called X" answered
  by memory (the pattern he questioned); weather and directions reading
  `memory/places/` themselves (a folder place belongs to one feature).

## R9. Times from outside

- **Decision**:
  - weather: keep Open-Meteo's `utc_offset_seconds` and `timezone`
    from the reply (`features/weather/src/client.rs:149-160`), so every
    hour and day it keeps or shows is an `At` in the place's zone;
  - news: a date-time with no offset, or a bare date, is kept as a
    wall-clock time or a date with no zone (`Floating`), never as UTC
    (`features/news/src/client.rs:166-217`); its `since` argument is
    read in the person's zone;
  - files: unchanged in kind (`taken` with `zone` or none), told to the
    agent as "no zone given" when none;
  - calendar: a time with no zone is sent with the person's zone
    (`features/google_calendar/src/actions.rs:418-590`);
  - contacts' birthdays and all-day events stay `civil::Date`.
- **Rationale**: FR-017, FR-018, FR-019, FR-007.

## R10. Removing `[gateway] time_zone`

- **Decision**: the field goes from `sesh-core/src/lib.rs:1073-1076`,
  with `kernel.settings.zone` and the notifier's copy
  (`sesh-gateway/src/main.rs:131, 318`). The settings loader looks for
  the key before `deny_unknown_fields` does, and refuses with "`[gateway]
  time_zone` is gone: each person's zone comes from their browser (specs
  124)". `sesh setup` and `sesh init` ask nothing; `sesh user set <user>
  --zone <IANA>` and `sesh user list` (zone, and whether it was given)
  are the operator's only zone commands.
- **Rationale**: FR-020, FR-021; built fresh (ADR 0043 d30).

## R11. Schedules

- **Decision**: a schedule's zone is the owner's zone when it is made
  (`features/schedule/src/actions.rs:313` today takes the install's).
  `runs_words` (`actions.rs:318-329`), the log (`source.rs:321-327`), the
  ending day (`actions.rs:396, 419`) and the ended folder's name
  (`actions.rs:1271`) all use the schedule's own zone and say it.
  `when.rs` is unchanged.

## R12. Quiet hours, daily counts and limits

- **Decision**: quiet hours stay `HH:MM` and are read in the person's
  zone at that moment (`core/notify.rs:86-125`); `notify_prefs.day` and
  `directions_asked.day` become the day in the person's zone at the
  time, kept as a date with its zone beside it, so a zone change mid-day
  starts no new day by itself.

## R13. Commits and the operator's side

- **Decision**: `core/folders/git.rs:75-84` signs each commit with the
  owner's offset at that moment. The gateway's tracing timer stays
  RFC 3339 `Z`. `sesh audit` reads a bare date in UTC and prints which
  zone it read it in; the doctor's audit line ends in `Z`
  (`sesh-cli/src/doctor/mod.rs:331`). Backups and eval stamps already
  end in `Z`.

## R14. The checks

- **Decision**: three in `crates/sesh-cli/tests/principles.rs` and the
  core's tests:
  1. `every_time_keeps_its_zone`: every `timestamptz` column in the core's
     and the features' schemas has its `_zone` sibling; no `bigint`
     column is named `*_at`, `*_until`, `*day` or `made`; `Slot::Time`
     and every core type a feature gets for a time is `At`.
  2. `a_kept_time_reads_the_same_after_a_zone_change`: writes a chat
     turn, a daily note line, a schedule log line, an audit row and a
     run under one zone, changes the person's zone, reads them back: the
     same moments, the files unchanged.
  3. `a_location_is_its_owners_alone`: the negative isolation tests of
     FR-033 and FR-034 (another owner, an agent argument, the audit log,
     the log, an undeclared feature).
- **Rationale**: constitution X.

## R15. Spec numbers

- **Decision**: this is spec 124, as main's spec 123 already names it
  (its FR-036). The make-setup pull request (289), which also uses 123,
  takes 125. The ADR is 0118: 0115 is held by spec 109's branch, 0116
  and 0117 are on main.
