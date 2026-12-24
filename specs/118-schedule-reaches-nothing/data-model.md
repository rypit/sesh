# Data model: A schedule starts on a time, and the gateway reads no page for it

Nothing is added. Two things get smaller.

## Schedule (`schedules`, `features/schedule/schema.sql`)

| Column | Before | After |
| --- | --- | --- |
| `trigger` (JSON) | `{"every_minutes": n}`, `{"at": "HH:MM", "days": […]}` or `{"watch": url, "every_minutes": n}` | the first two only |
| `page_digest` | the digest of the page's text at the last check | removed |
| `seen_digest` | the digest the last run was started for | removed |

- The rights the feature's role holds on the table name neither column.
- `Trigger::stored` reads an interval or a time of day and no other
  key, so a page alone is no trigger, as any unknown trigger is none.
  No row names a page on a fresh install, and there is no migration
  (ADR 0043 d30).
- Every other column, the owner column and forced row-level security
  are unchanged.

### Trigger

- `Every { minutes }`: at least the shortest interval the settings
  allow.
- `Daily { at, days }`: a time of day in the person's time zone, on the
  days named or every day.

Exactly one, from the arguments `every_minutes`, or `at` with optional
`days`. No other argument makes a trigger.

## Outside service (`core/declare.rs`)

| Field | Before | After |
| --- | --- | --- |
| `hosts: Hosts` | `Hosts::At("http://…")` or `Hosts::Public` | removed |
| `at: &'static str` | | the service's default address; the operator's `[outside] <component>` replaces it |

`component`, `reply_max`, `secs`, `gap_ms`, `tools` and `services` are
unchanged. Every declared service can be given an address by the
operator, so `check_addresses` and `sesh-gateway features` no longer
tell two kinds apart.
