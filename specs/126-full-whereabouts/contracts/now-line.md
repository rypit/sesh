# Contract: the `Now:` line

Changes `specs/124-zoned-times/contracts/now-line.md` in one place: the
town becomes town, state and country (spec FR-004, research R4). Built
by `sesh_core::identity::now` from `Here`.

| Case | Line |
|---|---|
| all three named, within an hour | `Now: Sunday 27 December 2026, 22:42 (America/New_York, UTC-05:00), in Fairlawn, Ohio, US.` |
| older than an hour | `…, in Fairlawn, Ohio, US as of 3 days ago.` |
| no state named | `…, in Monaco, MC.` |
| state the same as the town | `…, in Berlin, DE.` (not `Berlin, Berlin, DE`) |
| only a country named (at sea) | `…, in PT.` |
| no place named, no location, location off or refused | `Now: Sunday 27 December 2026, 22:42 (America/New_York, UTC-05:00).` |

- Each level is outside words, written through `words::escape`'s
  plain-text rule; never a house number, street, postcode, point,
  accuracy, altitude, heading or speed.
- The country is `country_code`, two letters, upper case.
- The rest of the line is as spec 124 left it. The stub model and the
  eval read the line by `NOW_PREFIX` and the first `(`, unchanged.
