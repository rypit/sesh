# Data Model: Where the person is, to the postcode, on request

## `whereabouts` (core, one row a person; spec 124's table, changed)

Owner row under forced row-level security; read and written only by
`core/whereabouts.rs` (research R3). Built as if fresh: the table's first
step is rewritten.

| Column | Type | Meaning | Rules |
| --- | --- | --- | --- |
| `owner` | text, key | the person | from the sign-in or the core, never an argument |
| `zone`, `zone_from`, `zone_set` (+ `_zone`) | as spec 124 | the person's zone | unchanged |
| `location_on` | boolean, default true | the switch | off clears every column below |
| `location_refused` | boolean, default false | the browser refused | set by the page's report (R5); cleared by the next fix kept and by Clear |
| `lat`, `lon` | double | the exact point | on the globe (`sane`); read only by features that declare location, never returned to an agent unrounded |
| `accuracy_m` | int | the point's accuracy | 0 to 20,000,000 (`sane`) |
| `taken` (+ `taken_zone`) | bigint | when the fix was kept | as spec 124 |
| `place` | jsonb, null | what the map service named for the point last looked up, from the town up | keys of `Place` only, each text ≤ 200 characters; outside words |
| `place_lat`, `place_lon` | double, null | the point `place` was looked up for | looked up again past 1 km (`PLACE_KM`) |

State: **off** (`location_on` false, nothing kept) · **refused**
(`location_refused`, nothing kept) · **none** (on, no point) · **kept**
(a point, its place once looked up). Turning off, Clear and a refusal
empty the point, its accuracy, `taken`, `place`, `place_lat` and
`place_lon`.

Removed: `town`, `town_lat`, `town_lon` (in `place`, `place_lat`,
`place_lon`). Not kept, ever: house number, street, neighbourhood,
altitude, heading, speed.

## `Place` (in `place`; Rust `whereabouts::Place`)

`town`, `county`, `state`, `postcode`, `country`, `country_code` (two
letters, upper case); each optional. `town` follows
`seams::geocode::town_of`. No other key is read from the map service's
answer.

## `Where` (Rust, `core/whereabouts.rs`; new)

`Kept(Location, Option<Place>) | Off | Refused | None`: what the current
location tool answers from. `Location` is spec 124's (point, accuracy,
taken) with `town` moved into `Place`.

## `Here` (Rust, `sesh_core::identity`; replaces `Town`)

`town`, `state`, `country` (code), `age` seconds: what the `Now:` line
names (contracts/now-line.md).

## Rounded point (in the tool's result)

`latitude`, `longitude`, each rounded to two decimals (about 1.1 km of
latitude); never more digits.

## Remembered place page (person's folder; places' now)

`memory/places/<slug>.md`, the form of spec 124's
`contracts/folder-times.md` § Remembered places: header `name`, `also`,
`summary`, `address`, `point` (`lat,lon`, at most six decimals as the
person gives it; two when taken from the location), `zone`; below it,
the person's details as lines. Kept by places
(`contracts/folder-places.md`); never names when the person was there.

## Places index (person's folder)

`memory/places/INDEX.md`: one line a place, `name` (and `also`) with its
`address`, written by places from the pages' headers. Nobody edits it.
