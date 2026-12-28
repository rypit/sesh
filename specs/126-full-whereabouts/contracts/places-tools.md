# Contract: places' new tools

Words by `specs/047-shorter-tool-list/contracts/tool-words.md`. Both are
`places` actions, so the agent's tools are `places_current_location` and
`places_remember`.

## `places.current_location`

- `Does::Read`, `Surfaces::TOOL`, in any run (chat, schedule, job).
- No arguments (`{}`; any field is refused by `deny_unknown_fields`).
- About: "Where the person last was, to the postcode: town, county,
  state, postcode, country, a point to about a kilometre, and how old it
  is. Never a street."

Kept:

```json
{
  "last_known": {
    "taken": "2026-12-27T22:40:12-05:00[America/New_York]",
    "age": "2 minutes ago",
    "stale": false,
    "approximate": false
  },
  "point": { "latitude": 41.13, "longitude": -81.61, "accuracy_m": 12 },
  "place": {
    "town": "Fairlawn", "county": "Summit County", "state": "Ohio",
    "postcode": "44333", "country": "United States", "country_code": "US"
  }
}
```

- `point` is rounded to two decimals, never more.
- `stale` is true when taken more than 24 hours before (`STALE_SECS`),
  with `"note": "Older than a day: they may have moved."` beside it.
- `approximate` is true past `ROUGH_M` (1,000 m).
- `place` is `null` when the map service named nothing, with
  `"place_note": "No place was named for this point."`; a level not
  named is left out.
- `place` is outside words: the result carries the core's untrusted
  label, and the feature's `about` says names are data.

None kept: `{"location": "off"}`, `{"location": "refused"}` or
`{"location": "none"}`, with a fixed sentence each ("Location is off in
Account.", "The browser refused its location.", "No location taken
yet: they need the chat app open.").

The result is never audited; the gate records the call.

## `places.remember`

- `Does::Change`, asked every time (`asked!`), `Surfaces::TOOL`, in a
  chat only (a background run writes no place, spec 124).
- About: "Save a place the person names, or add to one: its page in
  their places. They're asked with the lines that change."
- Arguments:

| Name | Type | Doc |
| --- | --- | --- |
| `name` | string, 1–60 | What the person calls it. |
| `also` | strings, ≤5 | Other names they use for it. |
| `here` | bool | Take town, postcode, a rough point and zone from where they last were. |
| `address` | string ≤200 | As the person gave it, in place of `here`. |
| `point` | string `lat,lon` | As a map gave it, in place of `here`. |
| `zone` | IANA name | In place of `here`. |
| `detail` | string ≤500 | A line to add below the header. |

- With `here`, the page's `address` is the kept levels written out
  (`Fairlawn, Ohio 44333, US`) and its `point` the rounded one.
- `here` with `address`, `point` or `zone` is refused; `here` with no
  location kept is refused with the tool's "none" sentence.
- A new `name` that is another place's name or `also` is refused,
  naming it.
- The card shows the page's lines that differ (`cards::folder::differ`,
  `file_blocks`) and its index line; yes writes the page and
  `INDEX.md` in one folder change.
