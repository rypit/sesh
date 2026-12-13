# Feature Specification: Places without a home

**Feature Branch**: `claude/project-thread-6hk7pk`
**Created**: 2026-12-13
**Status**: Draft
**Input**: The person: "remove the concept of home location from the places feature. Memory or the agent chat can provide this context."

## Why

`places.nearby` searches around one point only: the household's home,
two numbers the operator sets (`[features.places] latitude,
longitude`). With none set it refuses ("The household's home is not
set"). So an agent cannot find a pharmacy near the hotel the person is
in, near their office, or near the town they named a minute ago, and a
household of people who live in different places shares one centre.

The agent already knows where the person is, or can find out: their
home place is in its identity block on every turn (`sesh user set
<name> --home …`, specs/024, "Home: Tromsø."), what they said is in
the chat and in their memories, and `places.geocode` turns a name into
coordinates. `weather.forecast` already takes coordinates the same way.

## Clarifications

### Session 2026-12-13

Nobody was there to ask. Each question was answered with the most
conservative reasonable choice, and the reason is given.

- Q: How does `nearby` learn where to search? → A: Two required
  arguments, `latitude` and `longitude`, with the same names and bounds
  as `weather.forecast`'s. Reason: one shape for coordinates across
  the features an agent calls together; required, because with no home
  there is nothing to fall back to, and a silent default (0, 0, or the
  stub's town) would answer about a place nobody asked for.
- Q: Should `nearby` also take a place's name and geocode it itself? →
  A: No. `places.geocode` does that and returns up to five matches; the
  agent picks one, which a feature cannot do well for it. A name would
  also be text the agent wrote reaching the service in two ways.
- Q: Is a centre a scope (constitution IV: the gateway derives every
  scope from the calling agent's owner, never from arguments)? → A: No.
  A scope is whose data is reached; a centre is where to look among
  public places, as `geocode`'s `query` and `weather.forecast`'s
  coordinates are. It reaches nobody's data and widens nothing. specs/051
  kept the home "the operator's setting, never an argument" only
  because there was a home; this change removes it.
- Q: What of an install whose `sesh.toml` still sets `latitude` or
  `longitude` under `[gateway.features.places]`? → A: The gateway
  refuses to start ("places has no setting latitude"), as for any
  unknown setting. sesh is built as if fresh (ADR 0043 d30): no
  migration and no alias. The operator deletes the two lines; `units`
  stays.
- Q: Does `weather` lose its home too? → A: Not here: the request
  named places. Weather keeps its default; the same change for it is a
  follow-up for the person to decide.
- Q: Is the person's home place (`users.toml`, specs/024) removed? →
  A: No. It is what the agent reads to know where "near me" is, and it
  is not part of the places feature.

## User Scenarios & Testing

### User Story 1 - The agent searches where the person means (Priority: P1)

Ana is away for work and asks for a pharmacy near her hotel. The agent
geocodes the hotel's name, then calls `places_nearby` with `kind:
"pharmacy"` and the hotel's `latitude` and `longitude`, and reads back
each pharmacy with its distance from the hotel.

**Independent Test**: through the kernel, with Nominatim faked at the
seam: a search around (0, 0) asks for the box around (0, 0); one
around (60, 10) asks for the box around (60, 10).

**Acceptance Scenarios**:

1. **Given** an agent granted `places`, **When** it asks nearby with a
   latitude and longitude, **Then** the service is asked for the box
   around that point and each place's distance is from that point.
2. **Given** no latitude, no longitude, or only one, **Then** the call
   is refused before anything is sent.
3. **Given** a latitude outside -90 to 90 or a longitude outside -180
   to 180, or either as text, **Then** the call is refused before
   anything is sent.

### User Story 2 - The operator sets no home for places (Priority: P2)

**Acceptance Scenarios**:

1. **Given** the feature's declaration, **Then** its only setting is
   `units`.
2. **Given** `[gateway.features.places] latitude = …` (or
   `longitude`), **Then** the gateway refuses to start, naming the
   setting.
3. **Given** stub mode or the eval, **Then** `sesh up` gives `weather`
   the stub's home and gives `places` nothing.

### Edge Cases

- The point never reaches the audit log: `latitude` and `longitude`
  are hidden numbers there already (`core/audit.rs`).
- Units, radius and distances work as specs/051 says, around the point
  given in place of the home.

## Requirements

- **FR-001**: `places.nearby` MUST take `latitude` (-90 to 90) and
  `longitude` (-180 to 180), both required, and search around them.
- **FR-002**: A call without both, or out of their bounds, MUST be
  refused before anything is sent.
- **FR-003**: Each place's distance MUST be from the point given.
- **FR-004**: The feature MUST declare no home setting; `units` is its
  only setting.
- **FR-005**: `sesh up` in stub mode and the eval MUST NOT write a home
  for `places`.
- **FR-006**: The tool's words MUST follow
  `specs/047-shorter-tool-list/contracts/tool-words.md`, say where the
  point comes from once, and the list MUST stay within
  `MAX_TOOL_LIST_BYTES`.
- **FR-007**: The conformance walk MUST pass with no change to it.

## Success Criteria

- **SC-001**: An agent finds places near any point it has, in one call
  after a geocode at most, with no operator setting.
- **SC-002**: `make check` passes, the conformance walk untouched.

## Assumptions

- **No ADR.** No principle, component boundary (Nominatim is still
  reached by `features/places/client.rs` alone, through `cx.outside`),
  scoping or approval rule, or threat-model line changes. What reaches
  Nominatim is still a box of coordinates; it is now the agent's point
  rather than the home's, as `weather.forecast` already sends the
  agent's coordinates to Open-Meteo.
- An existing install with a home under `[gateway.features.places]`
  must delete those two lines by hand.
