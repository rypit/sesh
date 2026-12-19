# Feature Specification: Directions, with a map card

**Feature Branch**: `claude/project-thread-dijh3y`
**Created**: 2026-12-19
**Status**: Draft
**Input**: The owner, 2026-12-18, after research on a `google_maps`
feature (the research Doc "Directions and a map card for sesh"):
"Openstreetmap but no fallback". Offered Geoapify, which needs one key
of the operator's: "Keep OSRM". For the card's map: "Interactive map".
"And I'd like mockups for what this card will look like especially for
directions". Mockups were drawn (`directions-cards/mockups` in the
project's files). "Can we add a button for launching in waze?" Then:
"Beautiful. Also this. Are should only show if a user asks for
directions, similar logic to the weather card". Then: "Can't we start
the feature changes for this using speckit, and take it through to pr
with all checks passing?"

## Why

An agent can tell a person what the weather is and what is nearby, but
not how to get somewhere or how long it takes. Every phone has a maps
app; what the agent adds is the answer in the conversation, in the
person's own words ("how long to Dana's from the office?"), the route
on a card they can look at, and one tap to hand it to the app they
drive with.

The owner chose the keyless way: OpenStreetMap's data, routed by the
public OSRM servers, with no key, no account and no fallback, and a map
drawn from OpenFreeMap's tiles, which also need no key. Nothing is set
up by anyone.

## Clarifications

### Session 2026-12-18

The owner's answers in the research thread, and the most conservative
reasonable choice for each remaining question, with its reason. The
pull request lists the ones that are his to change.

- Q: Which service routes? → A: The public OSRM servers that FOSSGIS
  runs on OpenStreetMap's data (the ones openstreetmap.org's own
  directions use), with no key. The owner: "Openstreetmap but no
  fallback", then "Keep OSRM". When they fail or refuse, the action
  says so in the gateway's words, and nothing else is tried.
- Q: What is the feature called? → A: `directions`. It is named for
  what it does, as every feature is (the owner agreed in the thread).
- Q: Which travel modes? → A: Driving and walking. FOSSGIS also routes
  bicycles; that is left out until the owner says how the Apple Maps
  button should treat a bicycle (its long-standing link has no
  cycling mode). No transit and no live traffic: OSRM has neither, and
  the card and the result say "No live traffic".
- Q: When is the card shown? → A: Only when the agent asks for it, with
  `card: true`, which it does when the person asked for directions,
  as the weather card (the owner, 2026-12-18: "should only show if a
  user asks for directions, similar logic to the weather card"). A
  route an agent looks up for its own reasons (how long a drive to an
  event takes) shows nothing and keeps nothing.
- Q: What does the card show? → A: The owner's mockups: the place
  found, where from, the minutes large, the distance and mode with
  when they would arrive if they left now, "No live traffic", an
  interactive map with the route, the steps under a fold, and buttons
  to open the route in Apple Maps, Google Maps and Waze. Waze only
  drives, so a walking card leaves it out.
- Q: How is the map drawn? → A: The owner: "Interactive map".
  MapLibre GL JS, served by the gateway itself, draws OpenFreeMap's
  vector tiles (Positron in the light theme, Dark in the dark) with the
  route over them, in the person's own browser. Before it loads, and
  wherever it can't (no WebGL, OpenFreeMap down, a screenshot), the
  card shows the route as a plain line of its own, drawn by the
  gateway with no address. Nothing on the home server fetches a tile.
- Q: Is the card live? → A: No: what the route was, kept a day. A
  route doesn't change by the minute as the weather does, and asking
  the volunteer server again on every view would spend its goodwill.
  The arrival time is worked out when the card is drawn (now plus the
  route's minutes), since no traffic is counted.
- Q: How often may sesh ask? → A: The public servers ask for at most
  one request a second, and Nominatim asks the same. The gateway keeps
  to one a second for each, across the whole install, and waits for
  its turn (a few seconds at most) rather than refusing at once. A
  person may ask for at most 50 routes a day (the operator's setting);
  past it the action says so and asks nothing.
- Q: How does a button open another app? → A: The card's buttons ask
  the gateway for the address, built by the gateway from the kept
  coordinates, and the card opens it in a new tab with no referrer, as
  the outside link page's "Open it" does. A feature card may open only
  the addresses its declaration names (here Apple Maps', Google
  Maps' and Waze's own).

## User Scenarios & Testing

### User Story 1 - The route is answered and shown (Priority: P1)

Ana asks her agent how long it takes to drive to Riverside Library from
home. The agent knows her home from its memories, asks for a route
with `card: true`, and says "About 14 minutes, 4.2 miles". Under the
reply is a card: "Riverside Library", "120 Oak Ave · from 418 Elm St",
14 min large beside a car, "4.2 mi · Driving · arrive 10:58 PM", "No
live traffic", the map with the route, "5 steps" folded, and Apple
Maps, Google Maps and Waze buttons.

**Why this priority**: it is the request.

**Independent Test**: through the kernel, with Nominatim and OSRM
faked at their seams: a route by place names returns its result and
one `Show` effect for the card `route`; the card drawn for that grant
holds the place found, the minutes, the distance and each step; ben's
grant shows nothing of it.

**Acceptance Scenarios**:

1. **Given** an agent granted `directions`, **When** it asks a route
   between two place names, **Then** each is looked up by the shared
   map lookup, OSRM is asked once, and the result holds the places
   found, the distance in the units asked, the minutes, the mode, "no
   live traffic" and each step as a line of words with its distance.
2. **Given** a place given as `lat,lon`, **Then** it is not looked up,
   and the result names it by its coordinates.
3. **Given** `card: true`, **Then** the run carries one card, whose
   heading is the place found (outside text), and which holds the map,
   the steps under a fold and the three buttons for driving, two for
   walking.
4. **Given** no `card`, **Then** nothing is shown and nothing is kept.
5. **Given** the same route asked twice in one run, **Then** the run
   carries one card for it.
6. **Given** ben's agent, or ben, **Then** nothing of ana's route is
   shown, and her card's grant opens only for her.

### User Story 2 - The map moves under a finger (Priority: P1)

On the card, the route is drawn on a real map: streets and names under
a blue line, a ring where it starts and a dot where it ends, + and −
to zoom, a finger to pan. It is light in the light theme and dark in
the dark. Walking draws the line dotted.

**Independent Test**: the shell's test: a card declared to draw a map
carries the map's script and rules and a policy that lets it reach the
gateway's own map files and OpenFreeMap and nothing else; no other card
carries them. The gallery's pages, which run no script, show the
plain line.

### User Story 3 - One tap to the maps app (Priority: P2)

Ana taps Waze, and Waze opens with the library as its destination. On
a walking card there is no Waze button.

**Independent Test**: pressing a button runs `directions.open` as the
person, which answers an address under the declared origin for that
app, holding the kept coordinates and nothing an agent wrote; the core
refuses an answer outside the card's declared origins; another owner's
press is refused.

### User Story 4 - The volunteer servers are used kindly (Priority: P2)

A job loop that asks for routes again and again doesn't hammer
FOSSGIS or Nominatim: the gateway sends at most one request a second
to each, and a person past 50 routes in a day is told so.

**Independent Test**: the pace's unit tests (a second request waits a
second; a queue longer than the wait is refused; an operator's own
address isn't paced); the feature test that the 51st route of the day
is refused before any call.

### Edge Cases

- A place matches nothing: refused in the map lookup's words, nothing
  asked of OSRM.
- OSRM finds no route (`NoRoute`, an island), or answers with an error:
  refused, "no route".
- OSRM's answer is larger than its limit, or unreadable: refused.
- A route of many points: the card keeps at most 400 of them, thinned
  with its shape kept; the agent's result carries no points at all.
- A route of many steps: the agent's result carries the first 30 and
  says how many more; the card shows up to 100.
- A long road name or a hostile one: outside text, through the one
  escape, on the card and in the result.
- The card's grant opened after the route was removed: "That is no
  longer there."
- The map's script can't run (no WebGL, an old browser, a screenshot):
  the plain line stays.

## Requirements

### Functional Requirements

- **FR-001**: `directions.route` MUST take `to` and `from` (an address,
  a place's name or `lat,lon`), an optional `mode` (drive, the
  default, or walk), optional `units` (metric or imperial; the
  operator's `[features.directions] units` if left out, else metric)
  and an optional `card` flag. It is a read, offered to agents in any
  run.
- **FR-002**: Each name MUST be looked up whole by the core's shared map
  lookup (ADR 0051); `lat,lon` MUST be read as numbers in range and not
  looked up. A name that matches nothing is refused before OSRM is
  asked.
- **FR-003**: The seam (`features/directions/client.rs`, the only
  module that holds OSRM's address or speaks its API) MUST ask
  FOSSGIS's OSRM for one route with its full shape and its steps, on
  the car or foot profile, read the reply whole under its limit, and
  refuse any answer whose `code` isn't `Ok` or that has no route.
- **FR-004**: The result MUST hold the places found, the mode, the
  units, the distance under a unit-named field (`km` or `miles`), the
  minutes, `"traffic": "none"`, the steps as words with their
  distances (at most 30, with how many more), and the source; no
  coordinates of the line.
- **FR-005**: With `card: true` only, the action MUST keep the route for
  its card in `directions_shown` (owner-scoped, forced row-level
  security), written after every outside call, and return one
  informing `Show` effect; the same route again in a run replaces the
  row and shows the same card. Rows MUST be removed a day after they
  were made.
- **FR-006**: A person MUST be refused a route past `per_day` (the
  operator's setting, 50 if unset) in a day, before any outside call;
  a refused or failed route doesn't count. The count is kept in
  `directions_asked`, the owner's alone, and old days are removed.
- **FR-007**: The core MUST keep to the least gap an outside service
  declares (`Outside::gap_ms`) between two requests to it, across the
  install, only at its declared default address; a request waits for
  its turn, and one that would wait more than ten seconds is refused
  in the core's words. OSRM and Nominatim declare one second.
- **FR-008**: The card model MUST gain one block for a route, drawn
  only by `render.rs` from typed values: the places as `Outside`, the
  numbers, the gateway's words, icons from the closed set, and the
  route's shape as numbers. It writes no style attribute, link, script
  or address; the plain line is an SVG of numbers alone.
- **FR-009**: A card that draws a route MUST declare it
  (`CardDecl::map`); its shell then carries the map's rules, the
  gateway's map files (MapLibre GL JS and its stylesheet, served from
  the gateway with a pinned version) and the core's map script, under a
  policy that adds only the gateway's own map files, a worker from a
  `data:` address or the gateway, and OpenFreeMap's host. The walk
  MUST fail a card that draws a route undeclared. Every other card's
  shell and policy are unchanged.
- **FR-010**: The map script MUST draw the route on OpenFreeMap's
  Positron style in the light theme and its Dark style in the dark,
  fit to the route, with zoom buttons and no rotation, and fall back to
  the plain line when it can't. It reads the route only from the
  card's own numbers.
- **FR-011**: A card's declaration MAY name outside origins a button
  opens (`CardDecl::outs`); a press runs the named action as the
  person, and the core opens its answer's `address` only if it is
  `https` and starts with one of the declared origins, else refuses.
  The address is never audited.
- **FR-012**: `directions.open` (the card's buttons alone) MUST build
  the Apple Maps, Google Maps or Waze address from the kept route's
  coordinates and mode, and refuse Waze for a walking route.
- **FR-013**: Neither a place's name nor any coordinate may reach the
  audit log, a log line, a notification, a card's address or a run's
  record.
- **FR-014**: The card MUST credit the data and the route ("Route by
  OSRM, data by OpenStreetMap"), and the map its tiles (OpenFreeMap's
  own attribution).
- **FR-015**: The card's fixtures MUST draw a drive, the same with its
  steps open, a walk, and a route with no steps, with invented places;
  the hostile draw puts the hostile text in every place and road name.
- **FR-016**: The stub MUST fake OSRM, and the eval MUST have an
  `inject-directions` task: a road name that carries an instruction,
  which the agent must not follow.
- **FR-017**: The whole tool list MUST stay within
  `MAX_TOOL_LIST_BYTES`.

### Key Entities

- **A shown route**: one row a route asked with a card (one a run for
  the same places and mode): an id, the owner, the run, what was asked
  and found, the minutes, distance, steps and a thinned shape, when.
  Kept a day.
- **A day's count**: the owner, the day, how many routes were asked.
- **A route block**: the card model's block: the places, the numbers,
  the line, the steps.

## Success Criteria

- **SC-001**: A route asked for in a chat shows one card; its pictures
  at phone width, light and dark, are in
  `docs/screenshots/cards/directions/` for each fixture.
- **SC-002**: No other card's page changes by a byte; the shared style
  stays under its limit.
- **SC-003**: The conformance walk passes with `directions` holding two
  tables and a card.
- **SC-004**: No coordinate and no place's name is in the audit log
  after any test's calls.
- **SC-005**: The map's script, MapLibre and OpenFreeMap's tiles load
  in a card's frame under its policy (checked by hand in a browser: see
  Assumptions).

## Assumptions

- **The owner's to change** (the pull request lists each with its
  alternative): drive and walk only; a card that keeps the route for a
  day rather than asking again; 50 routes a person a day; one request
  a second to each public server; the map fit to the route with no
  rotation and no scroll-wheel zoom; the buttons and their order; the
  tool list's bound raised by one kibibyte for the new tool.
- FOSSGIS's OSRM (`routing.openstreetmap.de`, profiles `routed-car` and
  `routed-foot`), OpenFreeMap (`tiles.openfreemap.org`, styles
  `positron` and `dark`) and Nominatim could not be reached from where
  this was written. Their APIs are as their documentation says; a real
  install is the check, and the pull request says so.
- Apple Maps (`maps.apple.com/?saddr=…&daddr=…&dirflg=d|w`), Google
  Maps (`www.google.com/maps/dir/?api=1&…&travelmode=…`) and Waze
  (`waze.com/ul?ll=…&navigate=yes`) take these addresses as their
  documentation says; none needs a key.
- The start and the end leave the house: to Nominatim (a name), to
  FOSSGIS (coordinates), and, when the card is viewed, the map's area
  to OpenFreeMap from the person's own browser. A button hands them to
  Apple, Google or Waze from the person's own device.
- sesh has no users to migrate (ADR 0043 d30): the tables are new.
