# Data model: Every time sesh keeps carries its own zone

## `At` (`sesh_core::time`)

A moment and the zone it was made in (research R1).

| Field | Meaning |
|---|---|
| `at` | the moment (`jiff::Timestamp`, whole seconds) |
| `offset` | seconds east of UTC at that moment, as computed when it was made |
| `zone` | an IANA name, or `UTC` |

- Text form: RFC 9557, `2026-12-27T14:11:00-05:00[America/New_York]`;
  `2026-12-27T19:11:00+00:00[UTC]` for the core's own times.
- Made by `Kernel::at(owner, secs)` (the owner's zone, `UTC` when none
  was given) or `At::utc(secs)` for the core's and the operator's own,
  where a time is written for someone to read; read back by
  `At::parse` (text) or `At::of(secs, zone)` (a column pair).
- Two `At`s compare by `at` alone.

Beside it, for what has no zone:

- `Floating`: a wall-clock date-time from outside that came with no
  zone (a photo's EXIF time with no offset, a news date-time with
  none). Never compared with an `At`; shown as "no zone given".
- `civil::Date`: a day with no time (a birthday, an all-day event, a
  day label of R3).

## Database columns (research R2)

Every column that holds a moment keeps it as today and gets a sibling:

```text
<name>       bigint (whole seconds) or timestamptz   -- the moment, unchanged
<name>_zone  text                                    -- '-05:00[America/New_York]'
```

`sesh_times_zone()` fills `<name>_zone` whenever a statement sets
`<name>` and leaves its zone unset, from `current_setting('sesh.zone')`
(the owner's zone, set by `Conn::begin`; `UTC` without one), and
clears it when `<name>` is set to null.

The tables and columns this covers (every one, from the inventory):

| Table | Columns |
|---|---|
| `audit` | `at` |
| `asks` | `created_at`, `expires_at`, `decided_at`, `hold_until`, `delivered_at` |
| `standing_rules` | `expires_at`, `created_at`, `revoked_at`, `last_matched_at` |
| `runs` | `queued_at`, `started_at`, `ended_at`, `posted_at` |
| `run_entries`, `run_calls` | `at` |
| `operations` | `started_at`, `ended_at` |
| `list_rows` | `at`, `ended_at` |
| `deferred` | `added_at`, `next_at`, `claimed_at` |
| `card_grants` | `created_at`, `expires_at`, `used_at` |
| `file_refs` | `created_at`, `expires_at` |
| `index_items` | `expires_at`, `updated_at` |
| `notes` | `made_at`, `posted_at` |
| `site_logins` | `saved_at` |
| `confirmations` | `created_at`, `expires_at`, `answered_at` |
| `folder_changes` | `started_at`, `settled_at` |
| `signin_methods` | `added_at`, `used_at` |
| `signins` | `began_at`, `used_at`, `checked_at`, `ended_at` |
| `first_links` | `made_at`, `ends_at`, `spent_at` |
| `sent_files` | `added_at` |
| `schema_steps` (`deploy/postgres/gateway.sql`) | `applied_at` |
| `browser_sites`, `browser_chat_sites`, `browser_person_sites`, `browser_downloads` | `at` |
| `directions_shown` | `made_at` |
| `files` | `created_at`, `read_at` |
| `files_uses` | `at` |
| `google_mail_drafts` | `at` |
| `job_skill_counts`, `job_rests` | `made_at` |
| `jobs` | `made_at`, `moved_at`, `ended_at` |
| `job_steps` | `wake_at`, `began_at` |
| `schedules` | `next_run_at`, `offered_at`, `ends_at`, `last_run_at`, `finished_at`, `created_at` |
| `weather_shown` | `made_at` |

Days and clock times that stay as they are, with a zone beside them:

| Table | Column | Becomes |
|---|---|---|
| `notify_prefs` | `day` | the day in the person's zone (text `YYYY-MM-DD`, as today) plus `day_zone` |
| `notify_prefs` | `quiet_from`, `quiet_to` | unchanged `HH:MM`, read in the person's zone at the time (FR-014) |
| `directions_asked` | `day` (UTC day number) | the day number in the person's zone, plus `day_zone` |
| `past_chats` `chats_kept` | `started` (text day) | the day the chat began in its own zone, plus `started_zone` |
| `files` | `taken`, `zone` | unchanged: `zone` null means `Floating` |
| `schedules` | `tz` | unchanged: the schedule's zone (now the owner's when made) |

## `whereabouts` (core, new; research R4)

One row per owner, forced row-level security, read and written only by
`core/whereabouts.rs`.

| Column | Type | Meaning |
|---|---|---|
| `owner` | text PK | the person |
| `zone` | text, null | IANA name; null = never given (UTC is used) |
| `zone_from` | `page` / `operator`, null | who set it last |
| `zone_set`, `zone_set_zone` | seconds + text | when |
| `location_on` | bool, default true | the person's switch in Account |
| `lat`, `lon` | double precision, null | the last known point, as the browser gave it |
| `accuracy_m` | integer, null | the browser's accuracy radius |
| `town` | text, null | from the reverse lookup |
| `town_lat`, `town_lon` | double precision, null | the point the town was looked up for |
| `taken`, `taken_zone` | seconds + text, null | when the point was taken |

Rules:

- `location_on = false` ⇒ `lat`, `lon`, `accuracy_m`, `town`, `taken`
  are null (CHECK).
- Turning location off, or clearing it, sets them null in the same
  transaction; there is no other copy and no history table.
- A zone name is written only if jiff's tz database knows it.
- Audit rows for a change name the step (`zone_set`, `location_kept`,
  `location_cleared`, `location_off`) and never a zone name, a point or
  a town.

## Remembered place (memory's folder; research R8)

`memory/places/<slug>.md`:

```text
name: Office
also: work, the office
summary: Sam's office
address: 1 Main Street, Springfield
point: 40.7128,-74.0060
zone: America/New_York
```

followed by entries, as a person's page. `memory/places/INDEX.md`
lists them as `people/INDEX.md` does. The library indexes them under
the label `place`.

## Files in the person's folder (research R3)

| File | Zone in header | Times |
|---|---|---|
| `chats/<yyyy>/<mm>/<yyyy-mm-dd>-<id>/001.md` | `zone:` | `started:`, `changed:` as RFC 9557; headings `## You · 2026-12-27 14:11 -05:00` |
| `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md` | `zone:` | lines `- 14:11 -05:00 text`; sections `## 14:11 -05:00 <source>: name` |
| `memory/MEMORY.md`, people, subjects, places | none | entry stamps stay a day: `(2026-12-27, …)` in the zone it was made |
| `schedules/<name>/schedule.md` | `tz:` (unchanged) | `when:` lines read in `tz` |
| `schedules/<name>/log.md` | `zone:` = the schedule's `tz` | `- 2026-12-27 10:00 -05:00 how…` |
| `schedules/ended/<name>-<yyyy-mm-dd>` | — | the day in the schedule's zone |
| commits | — | author and committer at the owner's offset |

A line whose zone differs from its file's adds the zone's name after
the offset.
