# Contract: the `Now:` line

Replaces `specs/024-identity-and-memory/contracts/identity-block.md`'s
line; built by `sesh_core::identity::now`, sent apart from the identity
block as today (`NOW_PREFIX`).

| Case | Line |
|---|---|
| zone given, location within an hour | `Now: Sunday 27 December 2026, 14:11 (America/New_York, UTC-05:00), in Lisbon.` |
| location older than an hour | `… (Europe/Lisbon, UTC+00:00), in Lisbon as of 3 hours ago.` (ages: minutes under an hour, hours under two days, then days) |
| no location, or location off | `Now: Sunday 27 December 2026, 14:11 (America/New_York, UTC-05:00).` |
| no zone ever given | `Now: Sunday 27 December 2026, 19:11 (UTC; no zone given yet).` |

- The offset is the zone's at this moment, `UTC±HH:MM`.
- The town is `whereabouts.town`, written through `words::escape`'s
  plain-text rule (it came from outside); never a point, an address or
  an accuracy.
- The stub model and the eval read the line by `NOW_PREFIX` and the
  first `(`; both change with it.
