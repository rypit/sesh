# 0051. A place by its name, in one call: a shared map lookup

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/053-no-home
- **Supersedes / Amends**: ADR 0043 d14 (Nominatim moves from `places`' seam to a core seam, `core/seams/geocode.rs`, which `places` and `weather` both use)

## Context

sesh keeps no home (specs/053): the agent says where a forecast or a
nearby search is for. It mostly knows a place by its name: the town the
person named, or the address it remembers they live at. With only
coordinates taken, every such question cost the agent a second tool
call, `places.geocode` first, and on a local model each call is another
model pass the person waits for. The person asked for one call, and
for weather to look a name up first and then ask for the forecast at
its coordinates.

`places` reached Nominatim, which finds addresses, towns and postcodes,
from its own seam; `weather` reaches Open-Meteo. Each adopted service
is reached through exactly one module (constitution VIII), and a
feature names no other feature (ADR 0043), so weather could neither ask
Nominatim nor call `places.geocode`. A first version gave weather
Open-Meteo's own geocoding API instead; it matches one name, not an
address, so a street address had to be split at its commas and guessed
at. The person chose one lookup for both features.

## Decision

1. **`places.nearby` and `weather.forecast` take a place by its name,
   or its latitude and longitude**, one or the other, never both. A
   name is looked up first, in the same call, and the search or the
   forecast is at the coordinates found; the result says what was
   found (`around` for a search, `place` for a forecast), so the agent
   and the person see what was matched. No match, or one with no
   coordinates, is refused before anything else is asked.
2. **The map lookup is the core's** (`core/seams/geocode.rs`): the one
   module that holds Nominatim's address and speaks its search API (a
   name's matches; places of one kind in a box around a point), read
   into a name and coordinates. It is a seam the core owns for several
   features, as OAuth is for the Google features. It reaches Nominatim
   through the calling feature's own `cx.outside`, so the operator's
   address, the reply limit, the timeout and the audit are the
   handle's, as for any outside service.
3. **A feature that uses it declares the core's `NOMINATIM`** among its
   outside services, that very declaration (`core::seams::SHARED`).
   The conformance walk lets the core's shared services be declared by
   more than one feature, and refuses one declared otherwise (another
   address, limit or time); every other service is still one
   feature's.
4. **Both features look a name up whole and take the first match**:
   an address, a town or a postcode; nothing is split or guessed at.
   `places` shapes what is found for the agent (and each place's
   distance); `weather` takes the coordinates and asks Open-Meteo.
5. What reaches Nominatim is the name the agent wrote, as
   `geocode`'s `query` already is: a place among public data, not a
   scope. The name is kept out of the audit log as every unlisted
   string is (its length only), and coordinates stay hidden.

## Consequences

- A question about a named place, or a street address, is one tool
  call, with one lookup and then the search or forecast.
- `weather` now reaches Nominatim too, through the core; it reaches no
  other geocoder. Nominatim's usage policy (one request a second for
  a household) holds as before: a forecast by name is one lookup.
- The first match can be the wrong place of that name. The result
  names what was found, and the agent can pass coordinates, or ask
  `places.geocode` for up to five matches, when it matters.
- The component map in `principles.rs` names `core/seams/geocode.rs`
  as Nominatim's module; stub mode's and the eval's places fake
  answers both features' lookups.
