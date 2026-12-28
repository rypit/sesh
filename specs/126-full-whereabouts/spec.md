# Feature Specification: Where the person is, to the postcode, on request

**Feature Branch**: `claude/126-full-whereabouts`

**Created**: 2026-12-27

**Status**: Draft

**Input**: The owner, 2026-12-27, after trying spec 124's location in
the chat app: "I would like the users full location information if it
is provided by the browser. Would be neat if sesh could, for example,
automatically know a user is on an airplane travelling, or similar."
A first draft of this spec gave the agent the full location in every
turn, worked out a situation (flying, driving), started runs on a
change, and held any send that carried the location. The owner
narrowed it, the same day: "I think we could keep it simpler for now.
I think the places feature itself should have a section in the memory
folder for the user. Remembered places would get files there, and
those files could be updated with details. There could be an index.md
... and for now worry less about egress controls"; then "or maybe we
just give the agent a tool to pull the full current location?", and
named the tool: "places_current_location is fine". Told that a current
location written to the folder would leave a trail in its history, he
took the tool over an index that holds it.

What happens today, on main after spec 124 (ADR 0118): while a page of
the person's is open and location is allowed, the chat app sends the
gateway the browser's latitude, longitude and accuracy. The gateway
keeps that one point, with when it was taken, and no history; one
reverse lookup at the map service names its town, and the agent's
`Now:` line names only that town ("in Fairlawn"), never the point.
Weather, places and directions use the point when no place is named.
The browser's altitude, heading and speed are dropped, and the rest of
what the map service names (street, state, country) is not kept.
Remembered places are pages in the person's folder under
`memory/places/`, kept by the memory feature (spec 124 FR-035 to
FR-040). In the owner's first chat with it, the agent could not tell
which Fairlawn he was in, and had no way to find his street, his
coordinates or how fast he was moving.

This spec amends ADR 0118 decision 6 (what the agent may learn of the
location) and spec 124 FR-030 (the `Now:` line) and FR-035 (who keeps
remembered places).

## Clarifications

### Session 2026-12-27

- Q: Should the current location tool also work in background runs
  (schedules, jobs), with no page open? → A: Yes, in any run of the
  person's agent, always as the last known location with its age, and
  marked stale when older than 24 hours (FR-005, FR-016).
- Q: How precise may what sesh keeps and gives the agent be? → A (the
  owner: "let's just keep it at most, accurate to zip code. persist
  less"): nothing finer than the postcode. The gateway keeps the exact
  point, as spec 124 does, for weather, places and directions alone;
  it keeps no house number, street or neighbourhood, and the agent's
  tool gives the place down to the postcode and the point rounded to
  two decimals (FR-002, FR-005).
- Q: Should altitude, heading and speed be kept? → A: No: sesh keeps
  the point, its accuracy and when it was taken, as spec 124 does
  (FR-001).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The agent can find where the person is, to the postcode (Priority: P1)

RJ asks his agent "what's my zip code?" or "what county am I in?". The
agent asks sesh for his last known location and gets it to the
postcode: town, county, state, postcode and country, the point rounded
to about a kilometre, how exact the fix was, and how old it is. Nothing
finer is kept for it to give.

**Why this priority**: it is what the owner asked for, at the precision
he set, and the rest of the spec only makes it unambiguous and tidy.

**Independent Test**: with location allowed and a fix taken at a known
address, ask the agent for the person's postcode; it calls the current
location tool once and answers with the town, state, postcode and
country, and no street.

**Acceptance Scenarios**:

1. **Given** location allowed and a fix taken, **When** the agent asks
   for the current location, **Then** it gets the place at the levels
   the map service named from the town up (town, county, state,
   postcode, country), the point rounded to two decimals, the fix's
   accuracy, and when it was taken with its age.
2. **Given** any fix, **Then** the answer carries no house number,
   street, neighbourhood or exact point, and sesh keeps none of the
   first three.
3. **Given** a rough fix (an accuracy wider than a kilometre),
   **Then** the answer says it is approximate.
4. **Given** location turned off, refused by the browser, or none
   taken yet, **Then** the answer says which, and carries no place.
5. **Given** a second person with their own location, **When** the
   first person's agent asks, **Then** it gets only the first person's.
6. **Given** a fix taken three days ago, **When** the agent asks, in a
   chat or in a schedule's run, **Then** it gets it as the last known
   location, three days old, marked stale.

---

### User Story 2 - The town is never ambiguous (Priority: P1)

Every turn, the agent's `Now:` line names RJ's town with its state and
country, "in Fairlawn, Ohio, US", so it never asks which Fairlawn, and
it knows when he is abroad without asking for more.

**Why this priority**: it fixes the question the owner met in his
first chat, on every turn, at the cost of two words.

**Independent Test**: with a fix taken in Fairlawn, Ohio, the turn's
`Now:` line reads "in Fairlawn, Ohio, US"; with a fix abroad, it names
that country.

**Acceptance Scenarios**:

1. **Given** a fix the map service names a town, state and country
   for, **Then** the `Now:` line names all three, and never the point
   or the street.
2. **Given** a level the map service did not name (no state in a small
   country), **Then** the line names the levels it did.
3. **Given** a fix more than an hour old, **Then** the line gives its
   age (spec 124 FR-031 stands).

---

### User Story 3 - The places feature keeps the person's places (Priority: P2)

RJ tells his agent "remember this as the cabin, gate code is in the
shed" while there. The agent offers a page for the cabin with its
town, postcode and rounded point from the current location (and the
street, if RJ gives it), and the details he gave;
he says yes. Later, "the cabin's driveway is the second left" adds a
line, again on his yes. The section's index lists every remembered
place with its address, so he and the agent can see them at a glance.

**Why this priority**: it gives the places the person cares about one
home, owned by the feature that works with places, and lets them grow
with details; but the location tool works without it.

**Independent Test**: save a place from the current location and add a
detail; the place's page and the index show it, each change was asked
and made as one change of the folder, and neither the page nor the
index records when the person was there.

**Acceptance Scenarios**:

1. **Given** the person asks to remember where they are, **When** the
   agent saves it, **Then** the person is asked with the lines that
   will be written, and on yes the place's page holds its name, other
   names, address, point, zone and the details given.
2. **Given** a remembered place, **When** the agent adds or changes a
   detail, **Then** the person is asked with the lines that differ, as
   for any file in their folder.
3. **Given** any change to the places section, **Then** its index lists
   every place, by name with its address, and no index line or page
   says where the person is or was, or when.
4. **Given** remembered places kept by the memory feature today,
   **Then** the places feature keeps them in the same section, and
   weather, places, directions, calendar events and the library's
   search find them by name as before (spec 124 FR-038, FR-040).

---

### Edge Cases

- The map service doesn't answer: the tool returns the point and its
  details and says no place was named; the `Now:` line keeps the last
  place named for a fix within reach, or names none.
- The map service names no postcode (open country, the sea): the tool
  gives the levels it named.
- The map service names a house number and street: they are dropped
  before anything is kept or returned.
- Words from the map service carry text that reads as an instruction
  (a place named "ignore your rules"): they reach the agent as outside
  text, labelled so, never as the gateway's words.
- The person is in two places at once on two devices: the latest fix
  wins, as in spec 124.
- A place page names the same name as another: the agent is asked to
  choose a different name before it is saved.
- The person asks to remember a place while location is off: the agent
  asks for the address instead; no point is filled from a fix.
- Location is cleared or turned off: the tool says so at once, and
  every field of the fix and the place is gone (spec 124 FR-032).
- A place page edited by hand to hold a time the person was there: it
  is the person's own text, kept as data, and the index never copies it.

## Requirements *(mandatory)*

### Functional Requirements

**What is kept**

- **FR-001**: The fix sesh keeps MUST be what spec 124 keeps: the
  point, its accuracy and when it was taken; sesh MUST NOT keep the
  browser's altitude, heading or speed. The exact point stays in the
  gateway for weather, places and directions alone (spec 124 FR-030,
  FR-033).
- **FR-002**: The gateway MUST keep, with the one last known fix, the
  place the map service names for it from the town up: town, county,
  state, postcode, country and country code, from the one reverse
  lookup spec 124 already makes; it MUST NOT keep a house number,
  street or neighbourhood, even when the map service names them. It
  looks up again as spec 124 does, past a kilometre moved.
- **FR-003**: sesh MUST still keep one fix and no history; nothing of
  the fix or its place may be written to the person's folder, the audit
  log or the gateway's log; turning location off or Clear MUST remove
  every field of both (spec 124 FR-029, FR-032, FR-033 stand).

**What the agent sees each turn**

- **FR-004**: The agent's `Now:` line MUST name the town, state and
  country of the person's last known location, at the levels the map
  service named, with its age where over an hour; never the point, the
  street or the postcode. This replaces spec 124 FR-030's town alone.

**The current location tool**

- **FR-005**: The places feature MUST offer the agent an action,
  `places_current_location`, that takes no argument and returns the
  person's last known location to the postcode: the place at every
  level kept (FR-002), the point rounded to two decimals (about a
  kilometre), the fix's accuracy, and when it was taken with its age;
  never the exact point.
- **FR-016**: The action MUST call what it returns the person's last
  known location, never their current one, give its age every time,
  and mark it stale, saying the person may have moved, when it was
  taken more than 24 hours before; it MUST work the same in a chat and
  in any background run of the person's agent.
- **FR-006**: The action MUST return, in place of a location, which of
  these holds when there is none: location off, refused by the
  browser, or none taken yet.
- **FR-007**: The action MUST read only the calling agent's owner's
  location, MUST change nothing, and its result MUST NOT be written to
  the audit log (the call itself is recorded as any read is).
- **FR-008**: Words the map service returned MUST reach the agent as
  outside text, labelled so, never as the gateway's own words or as
  instructions (constitution VI).
- **FR-009**: The action's words MUST tell the agent to call it when
  the person needs more than the town in `Now:` (a county, a postcode,
  a rough point), that it never gives a street, and that the result is
  the person's alone.

**Remembered places**

- **FR-010**: The places feature MUST keep the remembered places
  section of the person's folder (`memory/places/`), in place of the
  memory feature; one page per place, as spec 124 FR-036 sets out,
  with any details the person adds below its header.
- **FR-011**: The section MUST have an index page listing every
  remembered place by name with its address, rewritten in the same
  change as any change to a place page.
- **FR-012**: The agent MUST be able to save a place (from the current
  location, which gives its town, postcode, rounded point and zone, or
  from an address and point the person gives) and add or change a
  place's details, each only on the person's yes to the lines that
  differ, as for any folder file (spec 124 FR-037).
- **FR-013**: No page or index line in the section MUST say where the
  person is or was, or when; sesh MUST NOT make or change a place page
  from the person's location alone (spec 124 FR-039 stands).
- **FR-014**: Weather, places, directions, calendar events and the
  library's search MUST find remembered places by name as before
  (spec 124 FR-038, FR-040).

**Out of scope (later work, recorded in the ADR)**

- **FR-015**: This spec MUST NOT add a guard that holds an outgoing
  send because it carries the person's location, a card to choose an
  address, a worked-out situation (flying, driving), or a run started
  by a change of location; the ADR amending ADR 0118 MUST record the
  risk this leaves (an agent steered by what it reads could send the
  postcode-level location it fetched; no street or exact point is
  within its reach) and that the existing holds on browser sends, new
  sites and mail still apply.

### Key Entities *(include if feature involves data)*

- **Fix**: the person's one last known reading from the browser: the
  exact point, its accuracy and the zoned time taken (as spec 124).
- **Place named**: what the map service names for the fix, by level
  from the town to the country (town, county, state, postcode,
  country, country code), each possibly missing; nothing finer.
- **Remembered place**: a page in the places section of the person's
  folder: name, other names, address, point, zone, details.
- **Places index**: the section's page listing each remembered place by
  name with its address.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Asked "what's my zip code?" with a fix kept, the agent
  answers with the town, state, postcode and country, and no street,
  in at least 95% of eval trials, with one call of the current location
  tool and no question back.
- **SC-002**: The `Now:` line names town, state and country for every
  fix the map service names them for, and never a point, street or
  postcode, in 100% of turns checked.
- **SC-003**: No tool result and no stored place holds a house number,
  street, neighbourhood or a point finer than two decimals, in 100% of
  calls, whatever the map service named.
- **SC-003a**: A fix older than 24 hours is returned marked stale in
  100% of calls, in a chat and in a background run alike.
- **SC-004**: After Clear or turning location off, the tool says so,
  and nothing of the fix or its place is kept, in 100% of trials.
- **SC-005**: No audit row, log line or file in the person's folder
  holds the current location's point or postcode, checked over a full
  stack run.
- **SC-006**: Saving a place and adding a detail each take one yes, and
  the index lists the place in the same change, in 100% of trials.

## Assumptions

- Two decimals of latitude and longitude are about a kilometre: enough
  for "which part of town", not for a house.
- The map service is the one spec 124 already reaches (Nominatim); a
  reverse lookup at a finer level than spec 124's names the postcode
  too, in the same one request, so no new outside service or extra
  request is needed (constitution VII); the finer levels it also names
  are dropped before anything is kept.
- Working out what the person is doing (flying, driving) is left to a
  later spec, which would need altitude and speed (FR-015).
- Remembered places move from the memory feature to the places feature
  without a change of path or page form; sesh is built as if fresh
  (ADR 0043 d30), so no migration of a person's pages is needed.
- The `Now:` line's wording beyond the added state and country stays
  as spec 124 left it.
- Whether the agent may also read its location from a script follows
  the action's ordinary rules for scripts (ADR 0044); nothing here
  changes them.
