# Feature Specification: The weather on a card

**Feature Branch**: `claude/project-thread-yahufd`
**Created**: 2026-12-18
**Status**: Draft
**Input**: The owner, 2026-12-18: "Can we also make the weather feature present cards? I'd like for them to look very pretty. Potentially with subtle animations, inspired by the iOS weather app". Then, in the work's thread: "Please show me mockups here". Six skies were drawn, each a painted background with moving rain, snow, cloud and stars. The owner: "Those are great but a little too graphically heavy. Let's keep the "card aesthetic" and maybe ditch the image backgrounds. Icons are ok though! Keep a dister rams philosophy". Four plain cards were drawn; the owner: "Yes!!!!". This spec is the plain card.

## Why

`weather.forecast` answers the agent with numbers, and the person gets
only what the agent makes of them: a sentence or a list. Every other
thing sesh shows a person is a card (specs/035, specs/037). The
weather is the one answer people already expect to *see*: the
temperature large, the next hours, the days ahead with their ranges.
As the owner put it, in Dieter Rams' spirit: as little design as
possible, and all of it there to be read.

## Clarifications

### Session 2026-12-18

The owner chose the plain card from the mockups; nothing else was
asked of him. Each
remaining question was answered with the most conservative reasonable
choice, and the reason is given. The pull request lists the ones that
are his to change.

- Q: When is the card shown? → A: Only when the agent asks for it,
  with `card: true`, which it does when the person asked about the
  weather. The owner, 2026-12-18: "Just want to make sure we only show
  these cards if the user asked for the weather. Agents that check the
  weather can request whether or not to show the card." A forecast an
  agent checks along the way (planning a walk, a morning brief) shows
  nothing and keeps nothing. When asked, the core's rules decide the
  rest: a card once a run, a reply's limit (`Settings::per_reply`), a
  background run's card on its posted result. (The first answer, a
  card with every forecast, is replaced.)
- Q: What does the card show? → A: Exactly the forecast the agent was
  given: the place found, the weather now, the days asked for; and the
  next twelve hours, which the agent is not given. Reason: the agent's
  words and the card beside them then agree; the hours are the one
  thing a picture carries better than a result.
- Q: Is the card live, or what was asked? → A: Live. The owner,
  2026-12-18: "Live would be cool." Each time the card is drawn it asks
  Open-Meteo again for what was asked (the same coordinates, units and
  days), and says it was read then. If that fails, it shows what was
  kept with the time that was read. `weather` keeps what was asked and
  what was shown for a day, then removes it. The cost: each view sends
  the place's coordinates to Open-Meteo again, and the card can differ
  from the reply above it, which was read earlier. (The first answer,
  what was asked and never read again, is replaced.)
- Q: Where does the look live? → A: In sesh's card model: one new
  block, drawn by `render.rs`, styled by a stylesheet of its own that
  only a card with a forecast carries. Reason: the owner may leave Open
  WebUI; nothing here depends on it but how a card reaches the chat,
  as for every card.
- Q: What does it look like? → A: The card as every sesh card is: the
  theme's surface and text, no background of its own, the icons of
  the cards' font, one accent (a yellow dot for the temperature now on
  today's bar) and blue only for a chance of rain or snow. The owner
  chose this over painted skies.
- Q: What moves? → A: Once, when the card is drawn: each day's bar
  draws from its low end to its high, and the dot settles after it.
  Nothing loops. CSS alone: no script, no picture, no address. Nothing
  moves for a person who asked for reduced motion.
- Q: Does the result gain the hours too? → A: No. See Assumptions.

## User Scenarios & Testing

### User Story 1 - The forecast is shown (Priority: P1)

Ana asks her agent what the weather is like in Lisbon. Under the
reply is a card: "Lisbon", 72° large beside a sun, "Clear" with the
day's high and low, what it feels like, the wind and the humidity, the
next hours with their icons, and each day asked for with a bar from
its low to its high.

**Why this priority**: it is the request.

**Independent Test**: through the kernel, with Open-Meteo and the map
lookup faked at the seam: a forecast returns its result and one
`Show` effect for the card `forecast`; the card drawn for that grant
holds the place found, the temperature now and one row a day; another
owner's grant draws nothing of it.

**Acceptance Scenarios**:

1. **Given** an agent granted `weather`, **When** it asks a forecast
   for a named place, **Then** the result is the forecast and the run
   carries one card, whose icon is the weather now there (clear,
   partly cloudy or cloudy, by day or night; fog, rain, snow or
   storm) and whose place is the name found, as outside text.
2. **Given** the same forecast, **Then** the card shows the next hours
   (the first as "Now", each with its icon, its chance of rain or snow
   where there is one, and its temperature) and one row a day asked
   for (the first "Today", then each weekday's name), each with its
   icon, its low, its high and a bar placed between the lowest low and
   the highest high of the days shown.
3. **Given** a forecast asked by latitude and longitude, **Then** the
   card shows no place's name and draws the rest.
4. **Given** the service answers with no current weather or no hours,
   **Then** the forecast is still returned and the card draws what
   there is: the days alone.
5. **Given** the same place is asked twice in one run, **Then** the
   run carries one card for it.
6. **Given** ben's agent, or ben, **Then** nothing of ana's forecast is
   shown, and her card's grant opens only for her.
7. **Given** a day has passed, **Then** what was kept for the card is
   gone.

### User Story 2 - It moves once, quietly (Priority: P2)

When the card is drawn, each day's bar draws from its low end to its
high, and the dot for now settles on today's. Then nothing moves. A
person who asked their device to reduce motion sees the same card,
still.

**Why this priority**: it is the owner's "subtle animations"; the card
is complete without it.

**Independent Test**: the stylesheet's test: every animation is inside
`@media (prefers-reduced-motion:no-preference)` and none loops; the
sheet holds no `url(`, no `@import` and no gradient; a card without a
forecast does not carry the sheet.

**Acceptance Scenarios**:

1. **Given** the light or the dark theme, **Then** the card is the
   theme's surface and text, as every card is.
2. **Given** reduced motion, **Then** nothing on the card moves and
   nothing is missing.
3. **Given** any other card, **Then** its page is byte for byte what
   it was.

### User Story 3 - The agent knows what the card says (Priority: P3)

The agent's result gains the weather now (temperature, what it feels
like, a word for the sky), so what it says and what the card shows are
one thing, and it can speak for the card where the person can't see it.

**Acceptance Scenarios**:

1. **Given** a forecast, **Then** the result holds `now` with its
   temperature and feels-like under names that say the unit
   (`temperature_f`, `feels_like_f`; `_c` in metric) and a `summary`,
   or no `now` when the service gave none.
2. **Given** the tool's words, **Then** they say the weather now comes
   back, and the whole tool list still fits a turn.

### Edge Cases

- A place's name is long, or hostile: it is outside text, drawn through
  the one escape, on at most two lines.
- The service names other units than asked for the weather now or the
  hours: refused, as for the days (specs/050).
- A day's or an hour's number is missing: that row draws without it; a
  day without both its low and high is left out of the card.
- Every day shown has the same low and high: each bar is the whole
  track.
- A weather code sesh doesn't know: a cloud for its icon, its word
  "unknown", as the result already says.
- The card's grant is opened after the forecast was removed: "That is
  no longer there."

## Requirements

### Functional Requirements

- **FR-001**: `weather.forecast` MUST take an optional `card` flag and,
  only when it is true, return with its result one informing effect
  that shows its card, in any run; left out or false, it shows nothing
  and keeps nothing. It stays a read, and its words still fit the
  tool list's limit.
- **FR-002**: The card MUST show the forecast for what that call asked
  (its coordinates, units and days), read again from Open-Meteo each
  time it is drawn, or, if that fails, what `weather` kept of the call:
  the place's name as first found (outside text, or none), the weather
  now, at most twelve hours and the days asked for, and when what it
  shows was read.
- **FR-003**: `weather` MUST keep that in a table of its own, the
  owner's alone (forced row-level security), written only after every
  outside call and only for a forecast whose card was asked for, and
  MUST remove it a day after it was read.
- **FR-004**: Neither a place's name nor its coordinates may reach the
  audit log, a log line, a notification, a card's address or a run's
  record; a card is named by an id only.
- **FR-005**: The card model MUST gain one block for a forecast, drawn
  only by `render.rs` from typed values: numbers, the gateway's own
  words, icons from the closed set, and the place as `Outside`. It
  writes no style attribute, link, script or address.
- **FR-006**: The forecast's rules MUST be a stylesheet of their own,
  with no `url(`, no `@import` and no gradient, carried only by the
  shell (and gallery page) of a card whose declaration says it draws a
  forecast; the walk MUST fail a card that draws one undeclared.
- **FR-007**: Every animation MUST be CSS, inside
  `@media (prefers-reduced-motion:no-preference)`, and none may loop.
- **FR-008**: The weather's icons MUST come from the cards' icon font,
  made again by `scripts/subset-icons.py` with nine more names; no
  other font, picture or emoji.
- **FR-009**: The seam MUST ask Open-Meteo, in the same one request,
  for the current weather and twelve hours beside the days, in the
  units asked (wind in mph for imperial), and MUST refuse a reply that
  names other units for a number it passes on.
- **FR-010**: The result MUST gain `now` (FR-009's temperature and
  feels-like under unit-named fields, and a summary); every field it
  has today stays as it is.
- **FR-011**: The card MUST credit the data ("Weather data by
  Open-Meteo.com"), as its licence (CC BY 4.0) asks.
- **FR-012**: The card's fixtures MUST draw clear, cloudy, rain, snow,
  storm and fog, by day and by night, and the days alone, with
  invented places; the hostile draw puts the hostile text in the
  place's name.
- **FR-013**: The stub's Open-Meteo MUST answer the new parts, in the
  units asked, and the eval's lighthouse keeps its instruction.

### Key Entities

- **A shown forecast**: one row a call (or one a run for the same
  place, units and days): an id, the owner, the run, where and what
  was asked, what came back, when. Kept a day.
- **A forecast block**: the card model's block: a place, the weather
  now, hours and days.

## Success Criteria

- **SC-001**: A forecast in a chat shows one card; its picture at
  phone width, in the light and the dark theme, is in
  `docs/screenshots/cards/weather/` for each fixture.
- **SC-002**: The tool list stays within `MAX_TOOL_LIST_BYTES`; the
  shared card style stays under its 12 KB; the forecast's sheet is
  under 4 KB and no other card's page changes by a byte.
- **SC-003**: The conformance walk passes with `weather` holding a
  table and a card: another owner's call, grant and read show nothing
  of the first's.
- **SC-004**: No coordinate and no place's name is in the audit log
  after any test's calls.

## Assumptions

- **The owner's to change** (the pull request lists each with its
  alternative): a card only when the agent asks, with the agent left
  to judge that the person asked about the weather; a day's keep; a live card that falls back to what was kept; the days the agent
  asked for, not always a week; the hours on the card but not in the
  result; the yellow dot and the blue chance of rain; the one movement.
- Open-Meteo's `current`, `hourly`, `forecast_hours`, `is_day`,
  `precipitation_probability` and `wind_speed_unit` are as its
  documentation says (read 2026-12-18). The service itself could not
  be reached from where this was written: a real install is the
  check.
- The time a forecast was read is shown in the person's own zone, as
  every card's times are; the hours and days are the place's own
  (`timezone=auto`), as its people read them.
- sesh has no users to migrate (ADR 0043 d30): the table is new.
