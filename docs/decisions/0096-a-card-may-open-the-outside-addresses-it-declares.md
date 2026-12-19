# 0096. A feature's card may open the outside addresses it declares

- **Status**: Proposed
- **Date**: 2026-12-19
- **Feature**: specs/098-directions
- **Supersedes / Amends**: amends ADR 0086 d4 (an outside address is
  opened by the core's link page alone)

## Context

The owner wants the directions card to hand the route to the person's
maps app: Apple Maps, Google Maps and Waze ("Can we add a button for
launching in waze?"). A card has no links (ADR 0041). Only the core's
link page opens an outside address (`Target::Out`, specs/090), and the
connect card the authority's pages (`Target::Beside`, ADR 0092).

## Decision

1. **A card declares the origins its buttons may open**
   (`CardDecl::outs`: a verb, the action it runs, and the origins, each
   `https` with its path's start: `https://maps.apple.com/`,
   `https://www.google.com/maps/`, `https://waze.com/ul`).
2. **A press runs the action as the person**, as every card button
   does, with the card's `about`; the action answers an `address`, and
   the core opens it (`Acted::Out`, a new tab with no referrer) only if
   it parses, is `https` and starts with one of the declared origins.
   Anything else is refused. The address is never audited or logged.
3. **The address is built by the feature from its own rows**, never
   from an agent's words; `directions` builds each from the route's
   kept coordinates.
4. **The walk checks it**: a drawn `Target::Out` button whose verb isn't
   declared fails, as an undeclared opening button does.

## Alternatives considered

- **A link on the card**: no card has one, by design.
- **The core's link page for each button**: two taps and a page to read
  for an address the gateway built itself.
- **The address in the button**: it would put coordinates in the card's
  page as an address, and the card would choose where to go.

## Consequences

- A card can send the person to a site, on their press; only the sites
  its declaration names.
- The places in the address leave from the person's own device to the
  app they chose.
