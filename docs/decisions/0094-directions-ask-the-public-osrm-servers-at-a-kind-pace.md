# 0094. Directions ask the public OSRM servers, with no key and no fallback, at a pace the core keeps

- **Status**: Proposed
- **Date**: 2026-12-19
- **Feature**: specs/098-directions
- **Supersedes / Amends**: amends ADR 0043 d5 (an outside service may
  declare a pace) and ADR 0051 (Nominatim declares one)

## Context

The owner asked for directions. Research weighed Google's Maps MCP
server (a billing account on the operator's Cloud project, no steps,
Google's display terms), Geoapify (one operator key), openrouteservice
(a key) and the public servers that OpenStreetMap's own website uses.
The owner chose OpenStreetMap "but no fallback", then "Keep OSRM" when
offered Geoapify. He doesn't want a maps engine at home.

FOSSGIS runs OSRM for openstreetmap.org at `routing.openstreetmap.de`
(car, bicycle and foot profiles), free and with no key, asking for at
most one request a second, a named client and no heavy use. Nominatim,
which `places` and `weather` already share through the core's map
lookup, asks for the same second. Nothing in sesh paced either.

## Decision

1. **A feature, `directions`**, with one read for agents,
   `directions.route`: two places (each an address or name, looked up
   by the shared map lookup, or `lat,lon`), drive or walk, and the
   units. Its seam, `features/directions/client.rs`, is the one module
   that holds OSRM's address or speaks its API; it asks for one route
   with its shape and steps. Bicycles are left out until the owner says
   how the Apple Maps button treats them.
2. **No key and no fallback.** When FOSSGIS refuses or fails, the
   action says so in the gateway's words and nothing else is tried.
3. **The core keeps the pace.** An outside service may declare the
   least gap between two requests to it (`Outside::gap_ms`). The core
   keeps one next-free instant a component, across the install: a
   request waits for its turn, and one that would wait more than ten
   seconds is refused. Only the declared default address is paced: an
   operator's own server, and a test's fake, are not. OSRM and
   Nominatim each declare a second.
4. **A person's day has a limit**: 50 routes unless the operator says
   otherwise (`[features.directions] per_day`), counted before any call
   and only for a route that was asked. A loop in a job meets it before
   it can lean on a volunteer's server for long.
5. **What leaves**: a place's name to Nominatim, as today; the two
   ends' coordinates to FOSSGIS. Neither reaches the audit log.

## Alternatives considered

- **Google's Maps MCP server**: better data, transit and traffic, but a
  billing account, no steps, and Google's rule that its routes be shown
  on a Google map. The owner chose OpenStreetMap.
- **Geoapify as a fallback**, or alone: steps and a static map, but one
  key the operator holds. The owner: "Keep OSRM".
- **Self-hosting OSRM or Valhalla**: no limits, but a maps engine and
  its data at home, which the owner ruled out.
- **A limiter in each seam**: `places` and `weather` would each think
  they had Nominatim's whole second.
- **Refusing at once when a request comes too soon**: simpler, but a
  person asking for two places would be refused for asking.

## Consequences

- A household shares FOSSGIS's and Nominatim's goodwill with every
  other user of them; at one request a second and 50 routes a person a
  day, sesh stays a light user.
- A route waits up to a few seconds when the household asks for many
  at once.
- Every `Outside` declaration says its gap, almost all `0`.
- No traffic and no transit: the card and the result say "No live
  traffic".
- The public servers could not be reached where this was written; their
  API is from their documentation, and a real install is the check.
