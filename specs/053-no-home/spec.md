# Feature Specification: No home

**Feature Branch**: `claude/project-thread-6hk7pk`
**Created**: 2026-12-13
**Status**: Draft
**Input**: The person: "remove the concept of home location from the places feature. Memory or the agent chat can provide this context." Then: "That whole idea of a users home being provided should be removed from sesh." And: "if I told the agent where I live, it should remember that, and without being told directly, it should use that address to determine nearby places or weather forecasts."

## Why

sesh kept a home in three places. The operator set the household's
home for `places` and for `weather` (`latitude`, `longitude` under
`[features.places]` and `[features.weather]`); `places.nearby` searched
only around it, and `weather.forecast` fell back to it. And each user
had a home place (`home` in `users.toml`, `sesh user set <name> --home
…`, specs/024), drawn in the identity block as "Home: Tromsø."

Each is a place someone typed once, for everyone, that the agent cannot
change. A pharmacy near the hotel the person is in, the weather in the
town they are going to, a household whose people live apart: all
answered about the wrong place, or refused.

The agent already has what it needs. When the person says where they
live it keeps that as a profile memory (`memory.remember` with
`profile`, "who they are, their family, their home"), and profile
memories reach it on every turn. What they said a minute ago is in the
chat. `places.geocode` turns an address into coordinates.

## Clarifications

### Session 2026-12-13

- Q: Does the user's home go as well as the features'? → A: Yes; the
  person asked for the whole idea to go.
- Q: Where does the agent take the place from? → A: The place the
  person means; else where they live, from its memories; an address
  goes through `places.geocode` first. The tools' words say so, once,
  on `latitude`.
- Q: How do `nearby` and `forecast` take it? → A: Two required
  arguments, `latitude` (-90 to 90) and `longitude` (-180 to 180), the
  same in both. Required, because there is nothing left to fall back to,
  and a silent default would answer about a place nobody asked for.
- Q: Should they take a name and geocode it themselves? → A: No.
  `geocode` returns up to five matches and the agent picks one, which a
  feature cannot do well for it.
- Q: Is a place a scope (constitution IV)? → A: No. A scope is whose
  data is reached; a place is where to look among public data, as
  `geocode`'s `query` is. It reaches nobody's data and widens nothing.
- Q: What of an install that still sets a home? → A: It is refused, as
  any unknown setting is: the gateway names `places has no setting
  latitude` (or `weather`), and `users.toml`'s `home` is an unknown
  field. sesh is built as if fresh (ADR 0043 d30): no migration, no
  alias. The operator deletes the lines.
- Q: Stub mode and the eval gave weather the stub's town as home; what
  now? → A: Nothing is set. The stub's scripted forecasts pass the
  town's coordinates, and the eval's forecast tasks name the town and
  its coordinates in the prompt.

## User Scenarios & Testing

### User Story 1 - The agent uses where the person is (Priority: P1)

RJ once told the agent where he lives; it remembered. Later he asks
"anything open for coffee nearby?" The agent reads its profile memory,
geocodes the address, and calls `places_nearby` with that point. Away
for work, he asks for a pharmacy near his hotel; the agent geocodes the
hotel and searches there. He asks whether it will rain where he lives;
the agent calls `weather_forecast` with the same point.

**Acceptance Scenarios**:

1. **Given** a latitude and longitude, **When** the agent asks nearby
   or a forecast, **Then** the service is asked about that point.
2. **Given** no latitude, no longitude, only one, either out of bounds
   or as text, **Then** the call is refused before anything is sent.

### User Story 2 - Nobody sets a home (Priority: P2)

**Acceptance Scenarios**:

1. **Given** `places` or `weather`, **Then** its only setting is
   `units`, and `latitude` or `longitude` under it is refused.
2. **Given** `home = …` in `users.toml`, **Then** it is refused;
   `sesh user set` has no `--home`; the identity block says nothing
   of a home.
3. **Given** stub mode or the eval, **Then** `sesh up` gives no feature
   a latitude or longitude.

### Edge Cases

- A point never reaches the audit log: `latitude` and `longitude` are
  hidden numbers there already (`core/audit.rs`).
- Units, radius and distances work as specs/050 and specs/051 say,
  around the point given.

## Requirements

- **FR-001**: `places.nearby` and `weather.forecast` MUST take required
  `latitude` (-90 to 90) and `longitude` (-180 to 180) and answer about
  that point; a call without both, or out of bounds, MUST be refused
  before anything is sent.
- **FR-002**: Neither feature MUST declare a home setting; `units` is
  each one's only setting.
- **FR-003**: A user MUST have no home: no `home` in `users.toml`, no
  `--home` on `sesh user set`, no home in the identity block.
- **FR-004**: `sesh up` in stub mode and the eval MUST write no home.
- **FR-005**: The tools' words MUST say where the point comes from
  (the place meant, else where the person lives from the agent's
  memories, an address through `places.geocode`), follow
  `specs/047-shorter-tool-list/contracts/tool-words.md`, and fit
  `MAX_TOOL_LIST_BYTES`.
- **FR-006**: The conformance walk MUST pass with no change to it.

## Success Criteria

- **SC-001**: Told once where the person lives, the agent answers
  "nearby" and "the weather here" for that place with no operator
  setting.
- **SC-002**: `make check` passes, the conformance walk untouched.

## Assumptions

- **No ADR.** No principle, component boundary (Nominatim and
  Open-Meteo are still reached by each feature's `client.rs` alone),
  scoping or approval rule, or threat-model line changes. What reaches
  each service is still coordinates; they are now the agent's.
- Memory's profile already covers a home; nothing in `memory` changes.
- An existing install deletes `latitude` and `longitude` under
  `[gateway.features.places]` and `[gateway.features.weather]` in
  `sesh.toml`, and any `home = …` in `users.toml`, by hand.
