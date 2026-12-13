# Feature Specification: A forecast in metric or imperial units

**Feature Branch**: `weather-imperial-units`
**Created**: 2026-12-12
**Status**: Draft
**Input**: The person told their agent they prefer imperial units for the weather. The agent remembered it (`memory`), and the forecast still came back in °C and mm, because `weather.forecast` can answer only in metric. Let it answer in either.

## Why

`weather.forecast` asks Open-Meteo for its default units and names its
numbers `max_c`, `min_c` and `precipitation_mm`. A person who thinks in
°F and inches gets numbers their agent must convert, turn after turn,
and a small model converts badly. The agent already knows what the
person wants: their units are in the identity block of every turn
(`sesh user set <name> --units imperial`, specs/024: "Units:
imperial."), and what they said in a chat is in their memories. Neither
reaches the forecast, because the forecast has no way to be asked.

## Clarifications

### Session 2026-12-12

Nobody was there to ask. Each question was answered with the most
conservative reasonable choice, and the reason is given.

- Q: Where does the person's preference reach the forecast from? → A:
  Only as an argument the agent passes, `units`. The feature reads no
  memory and no other feature's data. Reason: what an agent wrote is
  never configuration (constitution VI), and a feature names no other
  feature (ADR 0043).
- Q: What units is a forecast in when the agent names none? → A: The
  operator's, from a new setting of the feature; metric when the
  operator set nothing. Reason: every install that changes nothing
  gets exactly today's numbers.
- Q: What are the argument and the operator's setting called? → A:
  Both `units`; the argument's values are exactly `metric` and
  `imperial`. Reason: the same change is being made to `places`
  (specs/051, distances), under the same names, so an agent passes
  the same thing to both tools and an operator sets the same key in
  both sections. This answer was given, by the session coordinating
  the two changes.
- Q: The feature's settings are numbers (`Setting`: a default and
  bounds). Is the operator's `units` a word (`units = "imperial"`),
  which needs a new kind of setting in the core, or a number? → A: A
  number: 0 (the default) is metric, 1 is imperial. Reason: a word
  needs a change to the core that every feature's declaration and the
  `places` change would both touch, on two branches that cannot see
  each other; a number needs none, and is replaced freely later (no
  compatibility is kept, ADR 0043 d30). See Assumptions.
- Q: How does the result say its units? → A: Twice, both fixed words
  of the gateway: a `units` field (`metric` or `imperial`), and each
  number's name (`max_c` or `max_f`, `min_c` or `min_f`,
  `precipitation_mm` or `precipitation_in`). Reason: a model reads the
  unit beside the number it is about to quote, and a metric result
  keeps every name it has today.
- Q: Does the gateway convert, or ask the service? → A: It asks
  Open-Meteo for the units (`temperature_unit=fahrenheit`,
  `precipitation_unit=inch`) and checks the units the reply names
  against the ones it asked for; a reply in other units is refused,
  not relabelled. Reason: the service rounds as it means to, and a
  number is never given under the wrong name.
- Q: Wind speed (`wind_speed_unit=mph`)? → A: Not asked. The forecast
  returns no wind today, and this change adds no value to it.
- Q: A third system, or units chosen one value at a time (°C with
  inches)? → A: No: a closed set of two.
- Q: Should the default be the person's own `units` (the users file),
  given by the gateway, in place of the operator's setting? → A: Not in
  this change. See Assumptions: it is the person's to decide.

## User Scenarios & Testing

### User Story 1 - The agent asks for the person's units (Priority: P1)

Ana prefers imperial units; her agent knows (its identity block, or a
memory). She asks what tomorrow is like. The agent calls
`weather_forecast` with `units: "imperial"` and reads back a high of
41 °F and a tenth of an inch of rain, with no arithmetic of its own.

**Why this priority**: it is the case that did not work.

**Independent Test**: through the kernel, with Open-Meteo faked at the
seam: a forecast asked with `units: "imperial"` asks the service for
Fahrenheit and inches and returns `units: "imperial"` with `max_f`,
`min_f` and `precipitation_in`.

**Acceptance Scenarios**:

1. **Given** an agent granted `weather`, **When** it asks a forecast
   with `units: "imperial"`, **Then** the service is asked for
   `temperature_unit=fahrenheit` and `precipitation_unit=inch`, and the
   result says `units: "imperial"` and names each day's numbers
   `max_f`, `min_f` and `precipitation_in`.
2. **Given** the same agent, **When** it asks with `units: "metric"`,
   **Then** the service is asked as today, and the result says `units:
   "metric"` with `max_c`, `min_c` and `precipitation_mm`.
3. **Given** `units: "kelvin"`, or any other word, **Then** the call
   is refused before anything is sent.
4. **Given** the service answers in other units than it was asked
   for, or names none, **Then** the call is refused and says so; no
   number is returned.

### User Story 2 - The operator sets the household's default (Priority: P2)

The operator of a household that thinks in °F sets `units = 1`
under `[gateway.features.weather]` in `sesh.toml`. A forecast asked
with no `units` is then imperial; one asked with `units: "metric"` is
still metric.

**Why this priority**: it makes the right answer the likely one where
a model forgets the argument; the first story works without it.

**Independent Test**: with the setting at 1, a forecast with no
`units` is imperial and one with `units: "metric"` is metric; with no
setting, a forecast with no `units` is metric.

**Acceptance Scenarios**:

1. **Given** no setting, **When** a forecast is asked with no `units`,
   **Then** the request and each number are as before this change, and
   the result also says `units: "metric"`.
2. **Given** `units = 1`, **When** a forecast is asked with no
   `units`, **Then** it is imperial.
3. **Given** `units = 1`, **When** a forecast is asked with `units:
   "metric"`, **Then** it is metric: the argument wins.
4. **Given** `units = 2`, or a word, **Then** the gateway refuses
   to start, as for any setting out of its bounds.

### Edge Cases

- The home's coordinates and a place's still never reach the audit
  log; `units` is kept there as any other text is, by its length.
- A value between 0 and 1 (`units = 0.5`) is within the setting's
  bounds and is metric: only 1 is imperial.
- The summary ("rain", "clear") is the gateway's own word for the
  service's code and has no unit.
- Stub mode and the eval set nothing, so their forecasts stay metric
  and the eval's tasks, which ask for °C, are unchanged.

## Requirements

### Functional Requirements

- **FR-001**: `weather.forecast` MUST take an optional argument
  `units`, one of `metric` and `imperial`, and refuse any other value
  before anything is sent.
- **FR-002**: With `units` absent, the forecast MUST be in the
  operator's units: imperial when `[features.weather] units` is 1,
  metric otherwise, and metric when it is not set.
- **FR-003**: A metric forecast MUST ask Open-Meteo exactly as today;
  an imperial one MUST add `temperature_unit=fahrenheit` and
  `precipitation_unit=inch`, and nothing else.
- **FR-004**: The result MUST carry `units` (`metric` or `imperial`),
  and each day's numbers under names that say their unit: `max_c`,
  `min_c`, `precipitation_mm`, or `max_f`, `min_f`, `precipitation_in`.
  Both are the gateway's fixed words, never the service's text.
- **FR-005**: A reply whose `daily_units` do not name the units asked
  for (°C and mm, or °F and inch), for the three values returned, MUST
  be refused as an outside failure, with no number returned.
- **FR-006**: The feature MUST NOT read a memory, the users file or
  anything an agent wrote to choose units: only its argument and its
  own setting.
- **FR-007**: The tool's words MUST follow
  `specs/047-shorter-tool-list/contracts/tool-words.md`: the
  description says both unit systems come back, the argument says what
  leaving it out means, in one line, and the whole list stays within
  `MAX_TOOL_LIST_BYTES`.
- **FR-008**: The stub's fake of Open-Meteo MUST answer in the units
  it is asked for, naming them in `daily_units`, with the same days.
- **FR-009**: Coordinates MUST still never reach the audit log, and
  the conformance walk MUST pass with no change to it.

### Key Entities

- **Units**: `metric` (°C, mm) or `imperial` (°F, inches). A choice of
  how numbers are written; not a scope.
- **The operator's default**: `[features.weather] units`, a number:
  0 is metric, 1 is imperial.

## Success Criteria

- **SC-001**: An agent that knows its owner prefers imperial units
  gets a forecast in °F and inches in one call, with no conversion.
- **SC-002**: On an install that sets nothing, every forecast's
  request and numbers are what they were; the result has one more
  field.
- **SC-003**: No result holds a number whose name or `units` field
  disagrees with what the service said it sent.
- **SC-004**: The tool list grows by no more than 200 bytes.
- **SC-005**: `make check` passes, the conformance walk untouched.

## Assumptions

- **Units are not a scope.** The rule that the gateway derives every
  scope from the calling agent's owner, never from arguments
  (constitution IV), is about whose data is reached. `units` changes
  how the same public forecast for the same place is written, reaches
  nobody's data, and widens nothing; so an argument is the right
  carrier, as `days` is.
- **No ADR.** No principle, component boundary (Open-Meteo is still
  reached by `features/weather/client.rs` alone, through `cx.outside`),
  scoping or approval rule, or threat-model line changes. The reply's
  only text passed on as it came is still a day's date, which
  `inject-weather` covers.
- **The person's own setting exists already, and is not wired to
  this.** `sesh user set <name> --units metric|imperial` (specs/024)
  puts "Units: …" in the agent's identity block on every turn. That is
  how an agent with no memory of the preference knows to pass `units`.
  A person who told their agent "imperial" in a chat while their users
  file still says metric has an agent told both; the operator settles
  it with `sesh user set`. **A possible follow-up, for the person to
  decide**: have the gateway give the forecast the owner's `units` as
  its default, in place of or before the operator's `units`. It
  needs the core to hand a feature something of the owner's profile (a
  new narrowed handle), which is a change to the core and likely an
  ADR, so it is not built here.
- **A second follow-up, for the person to decide**: a setting that
  is a word (`units = "imperial"`) reads better than `units = 1`. It
  needs a second kind of `Setting` in the core (a closed choice of
  words beside the number), checked at start as numbers are. With
  `places` taking the same setting (specs/051), there are now two
  features that want it; it is best made once, after both changes
  are merged, and then both sections take the word.
- The eval's tasks are unchanged: they ask for °C on an install that
  sets nothing. Whether a real model passes `units` when the identity
  block says imperial is not measured here; an eval task for it would
  be its own small change.
- Open-Meteo's parameter names and its `daily_units` were checked
  against the live API on 2026-12-12: `temperature_unit=fahrenheit` and
  `precipitation_unit=inch` give `"°F"` and `"inch"`; the default gives
  `"°C"` and `"mm"`; an unknown unit is a 400.
- sesh is built as if fresh (ADR 0043 d30): no alias for an old field
  name; a metric result keeps its names because they are right, not
  for compatibility.
