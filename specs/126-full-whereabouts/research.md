# Research: Where the person is, to the postcode, on request

Each decision names what was chosen, why, and what else was weighed.
Everything is read from main after spec 124 (pull request 294).
Re-planned after the 2026-12-27 clarification: nothing finer than the
postcode, and no altitude, heading or speed.

## R1. The place to the postcode, from the lookup sesh already makes

- **Decision**: `seams/geocode.rs`'s reverse request asks at `zoom=18`
  in place of `zoom=10`, still `jsonv2` with `addressdetails=1`, because
  Nominatim names the postcode only at a fine zoom. A new
  `place_of(body)` reads only `town` (as `town_of` picks: town, city,
  village, municipality), `county`, `state`, `postcode`, `country` and
  `country_code`, and never reads `house_number`, `road`,
  `neighbourhood`, `suburb` or any finer key: they are dropped in the
  seam, before the answer leaves it. It is looked up again as today,
  past a kilometre moved (`TOWN_KM`, renamed `PLACE_KM`).
- **Rationale**: the same request, component and path at a finer zoom:
  no new way out (constitution II, VII, VIII). The point sent is the
  one spec 124 already sends (five decimals). Reading only the kept
  levels in the seam means nothing finer reaches a struct, a log or a
  row (spec FR-002).
- **Alternatives**: `zoom=10` (no postcode); a postcode lookup by a
  second request (twice the requests for one more level).

## R2. What the browser sends: unchanged but for a refusal

- **Decision**: the page keeps spec 124's watch and body (`lat`, `lon`,
  `accuracy`, `enableHighAccuracy: false`). Altitude, heading and speed
  are neither sent nor kept (spec FR-001). The one addition is R5's
  refusal report.
- **Rationale**: "persist less": a field never sent can't be kept or
  leaked; the GPS stays off as today.
- **Alternatives**: sending them and dropping them at the gateway (data
  crossing for nothing).

## R3. Where it is kept

- **Decision**: `whereabouts` (core `tables.rs`) gains `place jsonb`
  (the levels of R1, outside words, each trimmed and at most 200
  characters) and `location_refused boolean`; `town`, `town_lat`,
  `town_lon` become `place`, `place_lat`, `place_lon`. `clear` empties
  them with the point. Only `core/whereabouts.rs` reads or writes them
  (principles.rs's existing check).
- **Rationale**: one row a person, one point, no history (spec 124
  FR-029 stands). A jsonb for the place because its levels are the map
  service's words and any may be missing. Built as if fresh (ADR 0043
  d30): the table's first step changes, no migration.
- **Alternatives**: a column per level (six nullable text columns the
  core never reads one by one).

## R4. The `Now:` line

- **Decision**: `sesh_core::identity::Town` becomes `Here { town, state,
  country, age }`, and the line reads `…, in Fairlawn, Ohio, US` (the
  country as its code, upper case), skipping a level not named and a
  state the same as the town; age as today past an hour. `for_now_line`
  returns those three from `place`.
- **Rationale**: the code is short and never ambiguous; three levels fix
  the owner's "which Fairlawn?" with no postcode or point (spec FR-004).
- **Alternatives**: the country's name (long, in the map service's
  language).

## R5. "Refused by the browser"

- **Decision**: when the browser refuses (`code 1`), the page sends
  `POST /api/whereabouts/refused`; the gateway sets `location_refused`
  and clears any fix and place, and the next fix kept clears the mark.
  The tool says `refused` from it (spec FR-006).
- **Rationale**: today only the page knows the browser refused, and the
  gateway can't tell refused from none taken.
- **Alternatives**: saying "none" for both (the spec asks for which).

## R6. Places' section inside memory's

- **Decision**: a feature's folder place may lie inside another
  feature's (places' `memory/places/` inside memory's `memory/`); the
  path's owner is the feature whose place is the longest prefix of it,
  and `place_of(f, path)` refuses a path that a longer place of another
  feature holds. Two features may not declare the same place. A test
  over the registry (`sesh-features` `together/`) and the core's own
  test hold it; principles.rs gains `a_folder_path_has_one_owner`.
- **Rationale**: the owner asked for places' own section in the memory
  folder. Today the rule "no two features' overlap" is a comment only,
  and `owner_of` takes the first feature in the registry whose prefix
  matches: with nesting it would be memory.
- **Alternatives**: places at `places/` at the folder's root (not what
  the owner asked); memory declaring each of its subfolders and
  `MEMORY.md` (a place is a directory; the long-term file isn't one).
  This moves which module reaches a part of the person's folder: ADR
  0119 records it.

## R7. Places keeps the pages

- **Decision**: the page form is spec 124's (`contracts/folder-times.md`
  § Remembered places: header `name`, `also`, `summary`, `address`,
  `point`, `zone`), with the person's details as lines below the header.
  Places offers `places.remember`, in a chat only, `Does::Change`, asked
  every time (`asked!`) with a card that shows the lines that differ
  (`cards::folder::differ`, `file_blocks`). With `here`, it takes the
  address as the kept levels written out (`Fairlawn, Ohio 44333, US`),
  the point rounded to two decimals and the person's zone; an address
  and point the person gives are kept as given (they are the person's
  own words, not sesh's reading of where they are). Its index is
  `memory/places/INDEX.md`, written by places from the pages' headers in
  the same folder change as the page, and again by `changed` when a page
  changed some other way.
- **Rationale**: one owner for the section (FR-010, FR-011); the same
  rule as a person's page (spec 124 FR-037); a page made from the
  location holds nothing finer than the tool gives.
- **Alternatives**: keeping `memory.remember`'s `place` (memory would
  still write places' section).

## R8. What memory gives up

- **Decision**: memory loses `FileKind::Place`, `PLACES`, `remember`'s
  `place`, `address`, `point` and `zone`, and the places list in its
  `before_turn`; places gains the search kind `place` (FR-014, spec 124
  FR-040), a `before_turn` hook that gives the places index (at most
  1,000 characters), its folder `Place` with an edit action and its card
  (`places`), and `changed`. The eval task `place-remembered` saves with
  `places.remember`.
- **Rationale**: one module for the section; the agent keeps seeing the
  list on every turn, as with memory today.

## R9. The current location tool

- **Decision**: `places.current_location`, `Does::Read`,
  `Surfaces::TOOL`, no arguments, in any run (spec clarification). It
  reads `cx.whereabouts_state()` (a new read beside `cx.whereabouts()`,
  for features that declare `location`, giving data-model.md `Where`)
  and returns `contracts/places-tools.md`'s shape: `last_known` with
  `taken` (RFC 9557), `age`, `stale` (older than 24 hours,
  `STALE_SECS`), `approximate` (`ROUGH_M`), the point rounded to two
  decimals, its accuracy in metres, and `place` under the core's outside
  label; or `{"location": "off" | "refused" | "none"}`.
- **Rationale**: one call, nothing to fill in, so a small model uses it;
  rounding is done in the feature from the exact point the core keeps
  for weather and directions. The gate records the call as any read; no
  result is audited (FR-007).
- **Alternatives**: rounding the stored point (the owner chose to keep
  it exact for weather, places and directions).

## R10. What leaving the send guard out leaves

- **Decision**: no new hold (spec FR-015). ADR 0119 amends ADR 0118
  decision 6: the `Now:` line names town, state and country, and
  `places.current_location` gives the place to the postcode and the
  point to about a kilometre, in any run. It records the risk (an agent
  steered by what it reads could send that) and what still stands:
  specs/055 asks before a new site, specs/056 holds a page's sends, mail
  asks or follows the person's rule for exactly its recipients, Sheets,
  Slides and Contacts ask every time; and that no street or exact point
  is within the agent's reach.
- **Rationale**: the owner chose to "worry less about egress controls
  for now" and to keep the location coarse instead.
