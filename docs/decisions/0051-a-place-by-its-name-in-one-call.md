# 0051. A place by its name, in one call

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/053-no-home
- **Supersedes / Amends**: ADR 0043 d14 (weather also reaches Open-Meteo's geocoding API, from its own seam)

## Context

sesh keeps no home (specs/053): the agent says where a forecast or a
nearby search is for. It mostly knows a place by its name: the town the
person named, or the address it remembers they live at. With only
coordinates taken, every such question cost the agent a second tool
call, `places.geocode` first, and on a local model each call is another
model pass the person waits for. The person asked for one call.

`places` reaches Nominatim, which finds addresses; `weather` reaches
Open-Meteo. Each adopted service is reached through exactly one module
(constitution VIII), and a feature names no other feature, so weather
cannot ask Nominatim or call `places.geocode`.

## Decision

1. **`places.nearby` and `weather.forecast` take a place by its name,
   or its latitude and longitude**, one or the other, never both. A
   name is found in the same call; the result says what was found
   (`around` for a search, `place` for a forecast), so the agent and
   the person see what was matched. No match is refused before
   anything else is asked.
2. **`places` finds a name with Nominatim**, as `geocode` does, taking
   its first match: an address, a town or a postcode.
3. **`weather` finds a name with Open-Meteo's geocoding API**
   (`geocoding-api.open-meteo.com`, `GET /v1/search`), from its own
   seam, `features/weather/client.rs`, as the outside component
   `open-meteo-geocoding`. It matches a town or postcode, not a street:
   a name with commas is tried a part at a time, left to right, at
   most three, and the parts after the one tried pick among its
   matches by region or country; else the first match is taken.
4. What reaches either service is the name the agent wrote, as
   `geocode`'s `query` already is: a place among public data, not a
   scope. The name is kept out of the audit log as every unlisted
   string is (its length only), and coordinates stay hidden.

## Consequences

- A question about a named place is one tool call.
- The first match can be the wrong place of that name. The result
  names what was found, and the agent can pass coordinates, or ask
  `places.geocode` for up to five matches, when it matters.
- Weather can't find a street address on its own; it finds the town
  after it.
- Stub mode's and the eval's fakes answer Open-Meteo's geocoding at the
  stub's address, finding the stub's town alone.
