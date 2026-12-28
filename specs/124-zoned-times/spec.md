# Feature Specification: Every time sesh keeps carries its own zone

**Feature Branch**: `claude/project-thread-2ge98d`

**Created**: 2026-12-27

**Status**: Draft

**Input**: The owner, in the thread of spec 123 (sesh's own chat app),
2026-12-26 11:16 PM ET: "All times displayed by sesh should follow the
browsers time zone"; 11:19 PM ET: "Seshs server times should always be
utc", then, 11:21 PM ET: "Actually nvm. We can keep time zones in all
our timestamps in sesh. Setting a zone isn't important then in the toml
file, right?" He was told yes: each time keeps the zone it was made in,
a schedule keeps the zone it was set in, and work with no page open
takes the zone the person's browser last gave. Asked whether that
belongs in spec 123, 11:42 PM ET: "Own spec, right after". Spec 123
(merged as pull request 290) names this spec as 124 and leaves it four
things: a zone with every time sesh keeps, each schedule read in the
zone it was set in, the zone the browser last gave for work with no page
open, and `[gateway] time_zone` gone (its FR-036).

What happens today, on main after spec 123: sesh has one zone for the
whole install, `[gateway] time_zone` in `sesh.toml`, UTC when unset. A
person has no zone of their own, and the chat app sends none to the
gateway; it only shows times in the browser's zone. Where sesh keeps a
time:

- *The database*: about sixty columns in the core's and the features'
  tables hold a moment as seconds since 1970 (asks, standing rules,
  runs and their entries, operations, lists, deferred work, card
  grants, file references, the index, notes, confirmations, folder
  changes, sign-ins and first links, sent files; browser, directions,
  files, mail drafts, jobs, schedules and weather rows). The moment is
  right; the zone it was made in is lost. Only the audit log keeps a
  database time type, normalised to UTC. A person's quiet hours are two
  clock times and a day with no zone; the directions limit counts days
  in UTC.
- *The person's folder*: a chat's folder name, its `started` and
  `changed` lines and each message's heading (`## You · 2026-12-25
  09:14`); a daily note's path and its `HH:MM` lines; a memory entry's
  `(2026-12-25, …)` stamp; a schedule's log lines and an ended
  schedule's folder name: all are written as wall-clock text in the
  install's zone, with no offset. sesh reads them back in today's zone,
  so after the setting changes, or in the hour a clock change repeats,
  they turn into the wrong moments. Spec 122's data model already says
  a chat's `started` is "RFC 3339, the owner's time zone"; the code
  writes it without one. Each commit in the folder's history is written
  at offset zero.
- *Schedules*: each keeps its own zone (`tz:`) and its `when` lines are
  read in it, but its log, its ending day and the times it tells the
  person are written in the install's zone.
- *What the agent is told*: each turn's opening `Now:` line gives the
  day and time in the install's zone with the zone's name and no
  offset.
- *Outside*: the weather drops the place's offset Open-Meteo sends; news
  with no offset is taken as UTC; a photo's time keeps its offset only
  when the camera wrote one; a calendar event made with no zone takes
  the Google calendar's own zone.
- *The operator's side*: the gateway's log lines and backup names are
  in UTC and say so; `sesh audit` reads a date without a zone in the
  database's own zone, which nothing sets, and the doctor prints an
  audit time with no zone at all.

What this spec holds: every time sesh keeps or writes carries the zone
it was made in, as a moment that can't be misread; each person has a
zone of their own, the one their browser last gave, used for any work
done with no page open; a schedule keeps the zone it was set in; a time
that comes from outside keeps the zone it came with, or says it came
with none; and `[gateway] time_zone` is gone.

## Clarifications

### Session 2026-12-27

- Q: Should times no person ever sees (a card's expiry, a sign-in's
  last use) also keep a zone? → A: "All A" (the owner, 2:11 PM ET):
  yes, every time sesh stores keeps a zone, and an automated check
  catches one that doesn't (FR-001, FR-025).
- Q: When the person travels, should their quiet hours follow where
  they are now, or stay in the zone they were set in? → A: where they
  are now (the same answer): quiet hours are read in the person's
  current zone (FR-014).
- Q: When the agent adds a calendar event with a time but no zone,
  which zone should it use? → A: the person's zone in sesh (the same
  answer), so "noon tomorrow" in Lisbon is noon in Lisbon (FR-019).
- The owner, in the same message: "Also let's have the chat app
  request location so it always has it, "current/last known location"
  should be set and remembered by default". Folded into this spec, as
  the other half of where the person is now (User Story 7, FR-027 to
  FR-034).
- Q: Should the agent be told the person's town each turn, beside the
  time? → A: "Sounds good" (the owner, 2:13 PM ET, to the pick): yes;
  the `Now:` line names the town, and weather, places and directions
  use the exact point when no place is named (FR-030).
- Q: The owner, 2:12 PM ET: "Maybe we should have a remembered places
  section in the folder structure". Asked whether it goes in this spec
  as `memory/places/<name>.md` beside people and subjects → A: "Sounds
  good" (the same message): yes, in this spec (User Story 8, FR-035 to
  FR-040).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A time kept while travelling still means the moment it was made (Priority: P1)

Sam lives in New York and spends a week in Lisbon. On Tuesday at 09:14
in Lisbon she tells her agent to remember the hotel's door code is on
the fridge note, and chats about dinner. Back home, she opens that chat
and her daily notes. Each message, each note line and the memory entry
says 09:14 Lisbon time, the moment it was; her page shows it in New
York time because her browser is there now. Nothing she kept moved to
another hour, and the day each was filed under is the day it was where
she was.

**Why this priority**: it is what the owner asked for ("keep time zones
in all our timestamps"); without it a kept time can turn into the wrong
moment.

**Independent Test**: write a chat turn, a daily note line and a memory
entry while the person's zone is one place; change the zone to another;
read each back as a moment and in each file: every moment is unchanged
and every file still names the first zone.

**Acceptance Scenarios**:

1. **Given** a person whose zone is Europe/Lisbon, **When** they send a
   message at 09:14 there, **Then** the chat's file shows that message
   at 09:14 with Lisbon's offset, and the chat is filed under that day
   in Lisbon.
2. **Given** that chat, **When** the person's zone later becomes
   America/New_York, **Then** the moment of every message in it is the
   same as before, and the file is unchanged.
3. **Given** the night a clock goes back, **When** two messages are
   sent at 01:30 an hour apart, **Then** each keeps its own offset and
   the two read back as two moments an hour apart, in order.
4. **Given** any time sesh wrote in the person's folder, **When** it is
   read with no knowledge of any setting, **Then** it reads as exactly
   one moment.

---

### User Story 2 - Work with no page open uses the zone the person's browser last gave (Priority: P1)

Sam's morning brief runs at 07:00 while her phone is in her pocket.
The agent is told it is 07:00 where she last was, the brief's note goes
in that day's daily note, and anything it writes carries that zone.
Her husband Lee, at home in New York, has his own zone; his runs use
his. Nobody set a zone for either of them.

**Why this priority**: with `[gateway] time_zone` gone, this is how a
background run knows what time it is for the person.

**Independent Test**: sign in as one person from a browser in one zone
and as another from a browser in another; run a background run for
each with no page open: each run's `Now:` line and each written time is
in that person's last zone.

**Acceptance Scenarios**:

1. **Given** a person whose page last gave Europe/Lisbon, **When** a
   background run starts with no page open, **Then** the run's `Now:`
   line and every time it writes are in Lisbon's zone.
2. **Given** two people in one install whose browsers gave different
   zones, **Then** each one's chats, runs and files use their own zone,
   and neither's zone changes the other's.
3. **Given** a person who has never opened the chat app, **Then** their
   zone is UTC, the agent's `Now:` line says no zone has been given
   yet, and the operator can see that in `sesh user list`.
4. **Given** a person who opens the app from a laptop in one zone and a
   phone in another, **Then** their zone is the one the most recent
   request gave, and each time keeps whichever zone was theirs when it
   was made.
5. **Given** an agent, **Then** it cannot set or change any person's
   zone: only that person's signed-in page, or the operator, does.

---

### User Story 3 - A schedule keeps the zone it was set in (Priority: P2)

Sam sets "remind me to water the plants every Sunday at 10:00" while
at home in New York. In Lisbon the reminder still comes at 10:00 New
York time, and the schedule's card, its upcoming times and its log all
say New York. If she wants it to follow her, she changes its zone.

**Why this priority**: the owner was told this is how schedules behave;
today a schedule runs in its own zone but writes its log and its times
in the install's zone, so the two can disagree.

**Independent Test**: make a schedule in one zone; change the person's
zone; the schedule's next run, its upcoming times, its log lines and its
ending day all stay in the schedule's own zone, and say so.

**Acceptance Scenarios**:

1. **Given** a schedule made while the person's zone is
   America/New_York, **Then** it keeps that zone after the person's
   zone changes.
2. **Given** such a schedule, **When** it runs, **Then** its log line
   carries the schedule's zone, and the times it tells the person name
   the zone they are in.
3. **Given** a schedule with an ending day, **Then** it ends at the end
   of that day in the schedule's zone.
4. **Given** a schedule made with no page open, **Then** it takes the
   person's zone at the moment it was made.

---

### User Story 4 - The install has no zone setting (Priority: P2)

The operator sets up sesh and is never asked for a time zone.
`sesh.toml` has no `[gateway] time_zone`; a file that still has one is
refused with a message that says why, as for any key sesh doesn't
know.

**Why this priority**: the owner asked for it to go ("Setting a zone
isn't important then in the toml file, right?"), and two sources of a
zone is how times drift apart.

**Independent Test**: start sesh with a `sesh.toml` that names
`[gateway] time_zone`: it is refused, naming the key; without it, sesh
starts and asks nothing about zones.

**Acceptance Scenarios**:

1. **Given** a `sesh.toml` with `[gateway] time_zone`, **When** sesh
   starts or the doctor runs, **Then** it is refused, naming that key
   and saying each person's zone now comes from their browser.
2. **Given** `sesh setup`, **Then** it asks no zone.

---

### User Story 5 - A time from outside keeps the zone it came with, or says it had none (Priority: P3)

Sam asks about the weather in Lisbon from New York: the forecast's
hours are Lisbon's and say so. She shares a photo from her camera,
which wrote a time but no zone: the agent is told the photo was taken
at that wall-clock time with no zone given, not a guess. A news item
with only a date is a date, not midnight UTC. She asks the agent to add
lunch at noon tomorrow to her calendar while in Lisbon: the event is at
noon in her zone.

**Why this priority**: sesh shouldn't make up a zone, and shouldn't
throw one away.

**Independent Test**: feed each outside source a time with an offset
and one without: each kept or shown time carries the offset it came
with, and one without is marked as having none.

**Acceptance Scenarios**:

1. **Given** a forecast for a place, **Then** each hour and day kept or
   shown carries that place's offset.
2. **Given** a photo or document whose time has no zone, **Then** it is
   kept and told to the agent as a wall-clock time with no zone, never
   as UTC.
3. **Given** a news item dated with no offset, **Then** it is kept as
   given and never read as UTC.
4. **Given** the agent makes a calendar event with a time and no zone,
   **Then** the event is made in the person's zone.

---

### User Story 6 - The operator's view says the zone of every time (Priority: P3)

The operator reads `sesh audit`, the doctor and the gateway's log.
Every time printed carries its zone, and a time the operator types
without one is read in a zone the command names.

**Why this priority**: an unlabelled time on the operator's side is
the same ambiguity, read by the person fixing things.

**Independent Test**: run `sesh audit --since 2026-12-27` and the
doctor: each time printed ends in a zone or offset, and the command
says which zone a bare date was read in.

**Acceptance Scenarios**:

1. **Given** `sesh audit --since` with a date and no zone, **Then** it
   is read in UTC and the output says so.
2. **Given** any time the CLI, the doctor or the gateway's log prints,
   **Then** it carries an offset or `Z`.

---

### User Story 7 - sesh knows where the person is, or last was (Priority: P2)

Sam opens the chat app in Lisbon. The first time, her browser asks
whether sesh may use her location, and she allows it. From then on,
whenever a page of hers is open, sesh keeps her current location, and
remembers the last one when no page is open. "What's the weather
tomorrow?" and "find a pharmacy near me" need no place named. In
Account she sees the location sesh has for her and when it was taken,
and she can turn it off or clear it.

**Why this priority**: the owner asked for it with this spec ("have
the chat app request location so it always has it"); it is where the
person is, beside what time it is for them.

**Independent Test**: open the chat app with location allowed from one
place, then close it: sesh keeps that place and its time; a background
run and a weather question with no place use it; turning location off
in Account clears it and the next question asks for a place.

**Acceptance Scenarios**:

1. **Given** a person who has not chosen, **When** they open the chat
   app, **Then** the browser asks for their location, once.
2. **Given** location allowed, **When** a page of theirs is open,
   **Then** sesh keeps the latest location the browser gives, with the
   moment and zone it was taken in.
3. **Given** no page open, **Then** sesh uses the last location kept,
   and says how old it is when it is more than an hour old.
4. **Given** a weather, places or directions question with no place
   named, **Then** it uses the person's location.
5. **Given** the person turns location off in Account, **Then** sesh
   clears what it kept, asks for no location again, and a question
   that needs a place asks for one.
6. **Given** a person who refused location in the browser, **Then**
   sesh keeps none, asks no more, and the chat works as before.
7. **Given** another person in the same install, or any agent but the
   person's own, **Then** they can never read the person's location.

---

### User Story 8 - Places the person names are remembered in their folder (Priority: P3)

Sam tells her agent "my office is 1 Main Street". It saves a page for
the place in her folder, under remembered places, with its name, the
other names she uses for it ("work"), its address, its point and its
zone. Later "how long to get to work?" needs nothing more; she can
read and edit the page as she does a person's page.

**Why this priority**: the owner asked for it ("a remembered places
section in the folder structure"); it builds on location and zones.

**Independent Test**: save a place in a chat; the page is in the
folder with its fields; a directions question naming its other name
uses it; editing the page changes the answer; another person's agent
can't read it.

**Acceptance Scenarios**:

1. **Given** the person names a place and what they call it, **When**
   the agent saves it, **Then** a page for it is in their folder's
   remembered places with its name, other names, address, point and
   zone.
2. **Given** a remembered place, **When** a question names it or one of
   its other names, **Then** weather, places, directions and the
   calendar use its point and zone.
3. **Given** a remembered place's page, **When** the person edits it,
   **Then** the next answer uses the edit.
4. **Given** a place page, **Then** it holds no history of visits and
   is never written from the person's location alone.

---

### Edge Cases

- A browser gives a zone name sesh doesn't know, or none: the person's
  zone stays what it was (UTC if never set), and the page's Account view
  says which zone sesh is using.
- A device's clock is wrong: only the zone comes from the browser, never
  the time (as spec 123 already says).
- The same wall-clock time happens twice when the clock goes back: each
  kept time carries its offset, so the two stay apart and in order.
- A wall-clock time that never happens when the clock goes forward,
  given by a person or the agent (a reminder at 02:30): it is moved to
  the first moment after the gap, and the person is told the time it
  will be. A schedule keeps its present rule (skip a time that doesn't
  happen, run a repeated one once).
- A person's zone changes in the middle of a chat: messages before keep
  the old zone, messages after take the new one; the chat stays filed
  under the day it started.
- The day for a daily limit or a daily count (directions, notification
  counts) is the person's local day in their zone at the time.
- A person's zone changes between two background runs: the second run
  uses the new zone; nothing already written changes.
- The browser gives a location only while a page is open and allowed;
  sesh never wakes a device for one.
- A location the browser marks as rough (an accuracy circle wider than
  a kilometre) is kept with its accuracy, and a place-based answer says
  it is approximate.
- A location far older than a day is still the last known, and is used
  only with its age said.
- A contact's birthday or an all-day event is a calendar date, not a
  moment, and stays a date.
- The tz database sesh carries is older than a zone's newest rule
  change: times are written with the offset sesh computed, so a later
  update never changes a kept moment.

## Requirements *(mandatory)*

### Functional Requirements

**A time keeps its zone**

- **FR-001**: Every point in time sesh stores (database rows, files in
  the person's folder, the folder's commits, the audit log) MUST carry
  the zone it was made in: its offset from UTC and, where one is known,
  the zone's name, so that it reads as exactly one moment without any
  setting. This holds for times only sesh itself reads too (a card's
  expiry, a run's lease, a sign-in's last use).
- **FR-002**: A time MUST be made in the zone of the person it belongs
  to at that moment; a time that belongs to no person (a row with no
  owner, or one an operator's command makes) MUST be made in UTC and
  say so.
- **FR-003**: Reading a kept time back MUST use the zone and offset
  stored with it, never the person's current zone or any setting.
- **FR-004**: A time written in the person's folder MUST be readable by
  a person and a small model: a file that holds times MUST name the zone
  they were made in, once, in its header, and each time in it MUST
  carry its offset beside the wall-clock time, adding the zone's name
  only where it differs from the file's.
- **FR-005**: The day a time belongs to (a chat's folder, a daily note,
  an ended schedule's folder, a memory entry's date, a day's limit or
  count) MUST be its day in the zone it was made in.
- **FR-006**: Every commit sesh writes to a person's folder MUST carry
  the person's offset at that moment.
- **FR-007**: A calendar date with no time (a birthday, an all-day
  event) MUST stay a date and MUST NOT be turned into a moment.
- **FR-041**: A one-time wall-clock time given by the person or the
  agent that never happens in its zone (the hour skipped when clocks go
  forward) MUST be moved to the first moment after the gap, and the
  person MUST be told the time it will be; a repeating schedule keeps
  its rule (a time that doesn't happen is skipped, one that happens
  twice runs once).

**Each person's zone**

- **FR-008**: Each person MUST have one zone of their own, an IANA zone
  name, kept by the gateway.
- **FR-009**: The chat app MUST send the browser's zone with every
  request but the sign-in routes; the gateway MUST make it the person's zone when it is a zone
  sesh knows and differs from the one kept.
- **FR-010**: A person who has never given a zone MUST have UTC, and
  the agent's `Now:` line, the Account view and `sesh user list` MUST
  say no zone has been given yet; once one is given, the Account view
  and `sesh user list` MUST say whether it came from the browser or
  the operator.
- **FR-011**: Work with no page open (a background run, a schedule's
  run, deferred work, a job's step) MUST use the person's zone at the
  moment the work makes a time.
- **FR-012**: Only the person's signed-in page and the operator (`sesh
  user set`) MUST be able to set a person's zone; no agent, tool,
  feature argument or model output may.
- **FR-013**: The agent's `Now:` line MUST give the day and time in the
  person's zone, with the zone's name and its offset.
- **FR-014**: A person's quiet hours MUST be read in the person's zone
  at the time, so they follow the person when they travel (quiet hours
  are about where the person sleeps; a schedule, FR-015, is a rule they
  set for a place, so it keeps its zone).

**Schedules**

- **FR-015**: A schedule MUST keep the zone it was made in, which is
  the person's zone at that moment, until the person changes it.
- **FR-016**: A schedule's next runs, its log lines, its ending day and
  the times it tells the person MUST be in the schedule's own zone and
  MUST name it.

**Times from outside**

- **FR-017**: A time from an outside service or a file MUST be kept and
  passed on with the offset or zone it came with.
- **FR-018**: A time from outside that came with no zone MUST be kept
  and told to the agent as a wall-clock time with no zone, and MUST
  NOT be read as UTC or as the person's zone.
- **FR-019**: A calendar event the agent makes with a time and no zone
  MUST be made in the person's zone in sesh.

**The install's setting**

- **FR-020**: `[gateway] time_zone` MUST be removed; a `sesh.toml` that
  names it MUST be refused with a message saying each person's zone now
  comes from their browser.
- **FR-021**: `sesh setup` and `sesh init` MUST ask no zone.

**The operator's side**

- **FR-022**: Every time the CLI, the doctor and the gateway's log
  print MUST carry an offset or `Z`.
- **FR-023**: A time the operator types with no zone MUST be read in
  UTC, and the command MUST say so.
- **FR-024**: The database's own clock zone MUST be fixed by sesh, not
  left to the image's default.

**Checks**

- **FR-025**: An automated check MUST fail when a table, a file sesh
  writes or a type the core hands features holds a point in time with
  no zone; a calendar date (FR-007) and a wall-clock time from outside
  with none (FR-018) are the only kinds without one.
- **FR-026**: An automated check MUST show that every kept time reads
  back as the same moment after the person's zone changes.

**Where the person is**

- **FR-027**: The chat app MUST ask the browser for the person's
  location when it opens, unless the person has turned location off in
  Account or refused it in the browser; location is on by default. A
  person who refused in the browser and later turns location on in
  Account MUST be asked again, and told how to allow it in the browser
  where the browser keeps refusing.
- **FR-028**: While a page of the person's is open and location is
  allowed, the gateway MUST keep the latest location the browser gives,
  with its accuracy and the zoned time it was taken, sending a new one
  at most when it has moved more than 100 metres or ten minutes have
  passed.
- **FR-029**: sesh MUST keep only the person's last known location, as
  exact as the browser gives it, and no history of past locations: it
  lives in the gateway's store, not the person's folder, whose history
  would otherwise become a trail of where they went. Like the rest of
  the gateway's store, it is in sesh's encrypted backup, and a restore
  brings back only that one point.
- **FR-030**: The agent's `Now:` line MUST name the town of the
  person's last known location beside the time (and its age, by
  FR-031), never the point itself; the town is the place name the map
  service gives at town, city or village level, else its county or
  region, else none, looked up at most once for each kilometre moved;
  weather, places and directions MUST use the exact point when the
  person names no place.
- **FR-031**: Whenever sesh uses a location not taken in the last
  hour, what it says MUST give the location's age.
- **FR-032**: The person MUST be able to see their kept location and its
  time in Account, clear it, and turn location off; off clears it and
  stops the page asking. Account MUST say which of these holds: on with
  a location, on with none taken yet, off, or refused by the browser.
- **FR-033**: A person's location MUST be theirs alone: no other person,
  agent or the operator's commands may read it, it MUST NOT be written
  to the audit log or the gateway's log, and it MUST leave sesh only in
  a request to a weather or map service the person's question needs, or
  in the one lookup at the map service that names its town (FR-030).
- **FR-034**: An agent, a tool argument or model output MUST NOT set or
  change a person's location; only their signed-in page may, and
  clearing it from Account always works.

**Remembered places**

- **FR-035**: Each person's folder MUST have a remembered places
  section beside people and subjects, one page per place.
- **FR-036**: A place's page MUST hold its name, the other names the
  person uses for it, its address where known, its point and its zone,
  in the folder's plain header form.
- **FR-037**: A place page MUST be saved or changed by the same rule as
  a person's page; nothing the agent read from outside may make one by
  itself.
- **FR-038**: A question that names a remembered place, by name or one
  of its other names, MUST use its point and zone in weather, places,
  directions and calendar events.
- **FR-039**: The folder MUST NOT record where the person
  was or when: a place page is about the place, and sesh MUST NOT make
  or change one from the person's location alone.
- **FR-040**: Remembered places MUST be found by the library's search
  like people and subjects.

### Key Entities *(include if feature involves data)*

- **Zoned time**: a moment together with the zone it was made in: its
  offset from UTC, and the zone's name where one is known.
- **Person's zone**: the IANA zone the person's browser last gave, or
  the operator set; UTC with a mark that none was given, until then.
- **Schedule's zone**: the zone a schedule was made in; its rule is read
  in it.
- **Wall-clock time with no zone**: a time from outside that came with
  none; kept as given and marked as such.
- **Calendar date**: a day with no time (a birthday, an all-day event).
- **Remembered place**: a page in the person's folder for a place they
  named: name, other names, address, point and zone.
- **Last known location**: the person's latest location from their
  browser, its accuracy and the zoned time it was taken; one per
  person, cleared when they turn location off.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a person's zone changes, 100% of the times sesh
  kept for them, of every kind in the inventory above, read back as
  the same moments as before.
- **SC-002**: Every time in a person's folder can be read as one moment
  by someone who knows nothing of sesh's settings.
- **SC-003**: Two people in one install in two zones each see their own
  local time in every `Now:` line, file and card, with no setting made
  by anyone.
- **SC-004**: No time sesh keeps is read as UTC unless it was made in
  UTC or sesh says so.
- **SC-005**: An operator never sets or is asked for a zone to install
  and run sesh.
- **SC-006**: With location allowed, a question that needs a place and
  names none is answered for where the person is, or last was, with
  no question back, in the feature tests and in the eval's scripted
  turns.
- **SC-007**: After a person turns location off, sesh holds no location
  for them.

## Assumptions

- sesh is built as if fresh (ADR 0043 d30) and has no users yet: no
  stored time is converted, and a file or row in the old shape is not
  read.
- The chat app of spec 123 is the only page a person uses; it already
  shows every time in the browser's zone and needs only to send that
  zone.
- The tz database sesh already carries is the one used; no new
  component is adopted.
- A person's zone comes from the zone their browser reports, never from
  their location: the two are kept apart, and turning location off
  leaves the zone as it is.
- The town's name comes from the map service sesh already reaches for
  places, weather and directions (its reverse lookup); with it down, the
  `Now:` line names no town and nothing else changes.
- A schedule changing its own zone is an ordinary change to the
  schedule, asked as any other is.
- Showing times to the person stays spec 123's: in the browser's zone
  and clock style. This spec is about how times are kept and written.
