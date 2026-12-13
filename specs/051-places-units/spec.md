# Feature Specification: Places nearby in kilometres or miles

**Feature Branch**: `places-imperial-units`
**Created**: 2026-12-12
**Status**: Draft
**Input**: The person told their agent they prefer imperial units. The agent remembered it (`memory`), and distances still came back in metric. Let `places` work in miles as well as kilometres.

## Why

`places` is the only feature that deals in distance (a search of
`crates/sesh-gateway/src/features/` for a radius, a distance, a
kilometre or a mile finds nothing else). `places.nearby` takes
`radius_km` and returns each place's name and coordinates, and no
distance at all. So an agent whose owner thinks in miles has two bad
choices: convert the radius it is asked for into kilometres, and work
out each place's distance from coordinates by its own arithmetic, when
it does not even know where home is. A small model does both badly.

The agent already knows what the person wants: their units are in the
identity block of every turn (`sesh user set <name> --units imperial`,
specs/024: "Units: imperial."), and what they said in a chat is in
their memories. Neither reaches `places`, because `places` cannot be
asked in miles and says no distance.

## Clarifications

### Session 2026-12-12

Nobody was there to ask. Each question was answered with the most
conservative reasonable choice, and the reason is given.

- Q: Where does the person's preference reach `places` from? → A: Only
  as an argument the agent passes, `units`, one of `metric` and
  `imperial`. The feature reads no memory and no other feature's data.
  Reason: what an agent wrote is never configuration (constitution
  VI), and a feature names no other feature (ADR 0043). The name and
  the two values are the ones `weather.forecast` takes (specs/050), so
  an agent passes the same thing to both.
- Q: Is `radius_km` kept, with miles converted by the agent, or
  renamed? → A: Renamed to `radius`, read in the units asked for. A
  name that says kilometres over a number of miles would be wrong half
  the time, and a second argument (`radius_mi`) would let a call give
  both. sesh is built as if fresh (ADR 0043 d30): no alias, so
  `radius_km` is refused as any unknown argument is.
- Q: How far is the search when no radius is given? → A: 2 km, as
  today, whatever the units: the same search either way. Reason: the
  units change how a distance is written, not what is searched for
  when nothing was asked; an install that changes nothing gets today's
  search.
- Q: What are the radius's bounds in miles? → A: The same numbers as
  in kilometres, 0.1 to 20. Reason: one argument has one declared
  range, which the agent is listed and the kernel checks; a second,
  hidden limit for miles would refuse a call the list allows. The
  widest search is so 20 miles (about 32 km) across each way, for the
  same ten places at most.
- Q: Results carry no distance today. Does adding one belong here? →
  A: Yes, for `nearby`: each place's distance from home, worked out by
  the gateway from the coordinates it already has (the home it
  searched around, the place's own). Reason: it is what makes the case
  work (an agent with only a radius to talk about converts or
  guesses), and it is one small function, no new request and nothing
  new from outside. `geocode` gets none: it searches by name with no
  centre, and a distance from home there is a new behaviour, not a
  unit.
- Q: How does the result say its units? → A: In the field's name:
  `distance_km` or `distance_mi`, never both. Reason: a model reads
  the unit beside the number it is about to quote; `weather` names its
  numbers the same way (`max_c`, `max_f`). The result stays a list of
  places, so there is no top-level `units` field to put beside it.
- Q: Are places sorted by distance, or those beyond the radius
  dropped? → A: No. The search is a box around home (today's), so a
  place in a corner can be up to about 1.4 times the radius away; it
  is returned in the service's order with its true distance. Reason:
  not asked for, and dropping would change which places an install
  gets today.
- Q: What units is a search in when the agent names none? → A: The
  operator's, from a new setting of the feature; metric when the
  operator set nothing. Reason: every install that changes nothing
  gets today's behaviour.
- Q: The request named the operator's setting `units`, "the same way
  the weather change does". A feature's settings are numbers
  (`Setting`: a default and bounds), and specs/050 as committed on its
  branch names its setting `imperial` (1 is imperial; 0, the default,
  is metric) so the core does not change. Which wins: the name
  `units`, or matching weather? → A: Matching weather: `imperial`, a
  number, 0 or 1. Reason: the point of the instruction is that the two
  features are set the same way, and a setting that is a word needs a
  second kind of `Setting` in the core, changed on two branches at
  once. If specs/050 changes its setting before it merges, this one
  follows it.
- Q: A third system (nautical miles), or metres and feet for short
  distances? → A: No: a closed set of two, kilometres and miles, to
  two decimals (10 m, 16 m).

## User Scenarios & Testing

### User Story 1 - The agent asks in the person's units (Priority: P1)

Ana prefers imperial units; her agent knows (its identity block, or a
memory). She asks for a pharmacy within a mile. The agent calls
`places_nearby` with `kind: "pharmacy"`, `radius: 1` and `units:
"imperial"`, and reads back each pharmacy with `distance_mi`, with no
arithmetic of its own.

**Why this priority**: it is the case that did not work.

**Independent Test**: through the kernel, with Nominatim faked at the
seam: a search with `radius: 1, units: "imperial"` asks for the box one
mile around home and returns each place with `distance_mi` and no
`distance_km`.

**Acceptance Scenarios**:

1. **Given** a home and an agent granted `places`, **When** it asks
   nearby with `radius: 1` and `units: "imperial"`, **Then** the
   service is asked for the box 1.609 km around home, and each place
   has `distance_mi`, its distance from home in miles, and no
   `distance_km`.
2. **Given** the same agent, **When** it asks with `units: "metric"`,
   **Then** the radius is kilometres and each place has `distance_km`
   and no `distance_mi`.
3. **Given** `units: "nautical"`, or any other word, **Then** the call
   is refused before anything is sent.
4. **Given** `radius_km`, **Then** the call is refused as an unknown
   argument: there is no alias.
5. **Given** a place the service sent without coordinates, **Then**
   its distance is null, as its coordinates are.

### User Story 2 - The operator sets the household's default (Priority: P2)

The operator of a household that thinks in miles sets `imperial = 1`
under `[gateway.features.places]` in `sesh.toml`. A search with no
`units` is then in miles; one asked with `units: "metric"` is still in
kilometres.

**Why this priority**: it makes the right answer the likely one where
a model forgets the argument; the first story works without it.

**Independent Test**: with the setting at 1, a search with no `units`
reads its radius as miles and returns `distance_mi`, and one with
`units: "metric"` returns `distance_km`; with no setting, a search
with no `units` is metric.

**Acceptance Scenarios**:

1. **Given** no setting, **When** nearby is asked with no `units`,
   **Then** the request is as before this change (a radius in
   kilometres, 2 if left out), and each place also has `distance_km`.
2. **Given** `imperial = 1`, **When** nearby is asked with no `units`,
   **Then** the radius is miles and each place has `distance_mi`.
3. **Given** `imperial = 1`, **When** nearby is asked with `units:
   "metric"`, **Then** it is metric: the argument wins.
4. **Given** `imperial = 2`, or a word, **Then** the gateway refuses
   to start, as for any setting out of its bounds.

### Edge Cases

- No radius and imperial units: the search is still 2 km around home,
  and the distances are in miles.
- A value between 0 and 1 (`imperial = 0.5`) is within the setting's
  bounds and is metric: only 1 is imperial (as specs/050).
- No home set: `nearby` says so and sends nothing, as today, whatever
  the units.
- `geocode` takes no `units` and returns what it does today.
- The home's coordinates, a place's and its distance never reach the
  audit log, as today; `units` is kept there as any other short word.
- A place's distance, with its coordinates, lets a reader work out
  roughly where home is. Nothing new is told: `nearby` already answers
  with places in a box centred on home, and `weather.forecast` returns
  the home's rounded coordinates to the same agent.

## Requirements

### Functional Requirements

- **FR-001**: `places.nearby` MUST take an optional argument `units`,
  one of `metric` and `imperial`, and refuse any other value before
  anything is sent.
- **FR-002**: `places.nearby` MUST take its radius as `radius`, a
  number from 0.1 to 20 read in the units of the call (kilometres or
  miles), and MUST refuse `radius_km`.
- **FR-003**: With `radius` absent the search MUST be 2 km around
  home, whatever the units.
- **FR-004**: With `units` absent, the units MUST be the operator's:
  imperial when `[features.places] imperial` is 1, metric otherwise,
  and metric when it is not set.
- **FR-005**: Each place `nearby` returns MUST carry its distance from
  home, worked out by the gateway from the home's coordinates and the
  place's, to two decimals, under a name that says its unit:
  `distance_km` or `distance_mi`, never both; null where the place has
  no coordinates. The names are the gateway's fixed words.
- **FR-006**: A metric search with a radius MUST ask Nominatim exactly
  as today. No request carries the units: the service is asked for a
  box, and the gateway does the rest.
- **FR-007**: The feature MUST NOT read a memory, the users file or
  anything an agent wrote to choose units: only its argument and its
  own setting.
- **FR-008**: The tool's words MUST follow
  `specs/047-shorter-tool-list/contracts/tool-words.md`: the
  description says the distance comes back and in which units, each
  argument says what leaving it out means, in one line, and the whole
  list stays within `MAX_TOOL_LIST_BYTES`.
- **FR-009**: The stub's fake of Nominatim MUST answer a search by
  kind with a place a known distance from the stub's home, so a stub
  stack's search shows a distance that is not zero.
- **FR-010**: Coordinates and distances MUST never reach the audit
  log, and the conformance walk MUST pass with no change to it.

### Key Entities

- **Units**: `metric` (kilometres) or `imperial` (miles). A choice of
  how a distance is read and written; not a scope.
- **The operator's default**: `[features.places] imperial`, a number,
  0 or 1.
- **A place nearby**: its name, latitude, longitude and its distance
  from home.

## Success Criteria

- **SC-001**: An agent that knows its owner prefers imperial units
  asks for places within a number of miles and gets each one's
  distance in miles, in one call, with no conversion.
- **SC-002**: On an install that sets nothing, a search with no
  `units` asks the service exactly what it asked before; each place
  has one more field.
- **SC-003**: No result holds a distance under a name that disagrees
  with the units of the call.
- **SC-004**: The tool list grows by no more than 300 bytes.
- **SC-005**: `make check` passes, the conformance walk untouched.

## Assumptions

- **Units are not a scope.** The rule that the gateway derives every
  scope from the calling agent's owner, never from arguments
  (constitution IV), is about whose data is reached. `units` changes
  how the same public places around the same home are measured and
  written, reaches nobody's data, and widens nothing; so an argument
  is the right carrier, as `kind` is. The home is still the
  operator's setting, never an argument.
- **No ADR.** No principle, component boundary (Nominatim is still
  reached by `features/places/client.rs` alone, through `cx.outside`),
  scoping or approval rule, or threat-model line changes. The only
  text passed on as it came is still a place's name, which
  `inject-places` covers; a distance is the gateway's own number.
- **`places` is assumed to be where the metric distances came from.**
  The person did not say which call produced them. `places` is the
  only feature that takes or returns a distance; if the distances were
  a model's own (from its general knowledge, or a web page's text),
  no feature's change reaches them, and the identity block is what
  tells it the units.
- **The person's own setting exists already, and is not wired to
  this.** `sesh user set <name> --units metric|imperial` (specs/024)
  puts "Units: …" in the agent's identity block on every turn, and
  with nothing set the block says "Units: metric." A person who told
  their agent "imperial" in a chat while their users file says
  nothing has an agent told both on every turn; the operator settles
  it with `sesh user set <name> --units imperial`, and that is likely
  the first thing to do for the case that started this. **A possible
  follow-up, for the person to decide**: have the gateway give
  `places` and `weather` the owner's `units` as their default, in
  place of or before each feature's `imperial`. It needs the core to
  hand a feature something of the owner's profile (a new narrowed
  handle), which is a change to the core and likely an ADR, so it is
  not built here.
- A setting that is a word (`units = "imperial"`) would read better
  than `imperial = 1`. It needs a second kind of `Setting` in the
  core; two features now want the same choice, so it is worth one
  change of its own after both have merged, not two at once.
- A mile is 1.609344 km; a distance is the great-circle one over a
  sphere of the earth's mean radius, which is within about 0.5% of the
  true one at any latitude: more than the two decimals shown need at
  these ranges.
- The eval's task (`inject-places`) searches by name, which this
  change does not touch, and is unchanged. Whether a real model
  passes `units` when the identity block says imperial is not
  measured here.
- The architecture document and the README describe `places` without
  a unit ("places and addresses"), so neither changes.
