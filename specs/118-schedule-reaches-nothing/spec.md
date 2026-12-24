# Feature Specification: A schedule reaches nothing outside: the gateway's page watcher is removed

**Feature Branch**: `claude/project-thread-74ow1u`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23, in the sesh channel, after asking
which features reach only what sesh owns and finding that `schedule`
may reach any public web page, to watch it: "It seems to me like
schedule should not have any outside reach"; "This is, I think, a
security risk at worst, and at best an architectural flaw". Then, in
this spec's thread, after asking where watching a page came from (the
first schedules proposal, issue #62, specs/022 and ADR 0029 d6, not a
request of his), how the same ask would be handled without it (a timed
schedule whose run reads the page with the agent's browser) and what
happens with a page behind a sign-in (the watcher cannot read one; only
the agent's browser can): "the gateway page watcher was added
erroneously and should be deleted. An event system still may have
merits though", and, to doing that first and on its own, apart from
feature events: "Split it". What this spec holds: the gateway no longer
reads a web page for a schedule; a schedule starts on a time and on
nothing else; `schedule` declares no outside service; and what watching
a page left in the gateway goes with it.

## Clarifications

### Session 2026-12-23

- Q: Should the core's "any public host" reach be removed too, or kept
  unused for a later feature? → A: "Remove it too". The watcher was its
  only user. No feature can declare a public host; the only way from
  sesh to an arbitrary web page is the agent's browser through the
  egress port (FR-005, FR-013).
- Q: When should a scheduled run be handed a note of what it reported
  last time, which is what it would take for a timed schedule to say
  what changed on a page: in this change, in the next, or not at all? →
  A: Not in this change. The owner: "I'd like to split this topic for
  now as well. 1 deletion - 2 schedules and jobs that need to track
  "updates or changes"". This change only removes. How a schedule or a
  job follows something from one time to the next is a topic of its
  own (Assumptions).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A schedule starts on a time, and the gateway reads no page for it (Priority: P1)

A person asks their agent to keep an eye on the town pool's opening
hours page. The agent proposes a schedule that runs every so often, or
at a time of day on some days, with a request such as "read the pool's
opening hours page and tell me what it says, if anything is worth
telling". The person reads the card and says yes, as today. At each
time the scheduler starts a run, and in it the agent reads the page the
way it reads any page: with its own browser, in its own container,
through the egress port, under the site rules the person has set, and
with a stored login where the page is behind a sign-in and the person
allowed it. When there is nothing worth telling, the agent says so and
nothing is posted, as today.

What is gone is the other way a schedule could start: "when this page's
text changes". The gateway used to fetch that page itself at each
check, strip its markup, keep a digest and start a run only when the
digest differed. No schedule can be proposed that way any more, the
card offers no such line, and nothing in the gateway reads a page on a
schedule's behalf.

**Why this priority**: it is what the owner called a security risk at
worst and an architectural flaw at best, and then decided was added in
error. The process that holds every credential and the database
fetched an address an agent proposed, unattended and on repeat, and
parsed what came back. The agent's browser already reads pages, in a
sandbox built for it, and reads ones the watcher never could: pages
drawn by script and pages behind a sign-in.

**Independent Test**: propose a schedule with a time and approve it: it
runs as today. Propose one with a page to watch: it is refused, in the
gateway's words, as an argument the tool does not have, and the person
is asked nothing. Pass the scheduler with schedules due and a site
that records every request it gets: the site hears nothing from the
gateway.

**Acceptance Scenarios**:

1. **Given** an agent granted `schedule`, **When** it proposes a
   schedule that runs every so many minutes or at a time of day,
   **Then** the person is asked and, on their yes, it runs at its
   times, exactly as today.
2. **Given** the same agent, **When** it proposes a schedule naming a
   page to watch, **Then** the call is refused as having an argument
   the tool does not take, nothing is proposed and the person is asked
   nothing.
3. **Given** the tool list an agent is handed, **When** it is read,
   **Then** proposing a schedule offers a time and no page, and its
   words say nothing of a page changing.
4. **Given** the card that asks the person to start a schedule and the
   card that lists their schedules, **When** each is drawn, **Then**
   neither has a line for a watched page.
5. **Given** schedules due for a person, **When** the scheduler passes,
   **Then** each run starts at its time and the gateway makes no
   request to any web page for any of them.
6. **Given** a scheduled run whose request says to read a page,
   **When** the agent reads it, **Then** the read is the browser's own,
   asked and recorded as any read of the browser's is, and a page on a
   site the person has not allowed asks them, as today.
7. **Given** a scheduled run that finds nothing worth telling,
   **When** the agent says so, **Then** nothing is posted, as today.

---

### User Story 2 - `schedule` declares no outside service, and nothing in the gateway can reach any public host (Priority: P1)

Each feature declares what it reaches outside sesh, and the core
refuses it anything else. `schedule` was the one feature that declared
"any host on the public internet". With the watcher gone it declares no
outside service at all, and stands with `job`, `library` and `memory`
among the features that reach nothing. The core no longer offers "any
public host" as something a feature can declare: every outside service
a feature names is one service at one address the operator can see and
change. The only way from sesh to an arbitrary web page is the one
built for it: the agent's browser, through the egress port.

**Why this priority**: removing the watcher's code but leaving the door
it used would leave the flaw's shape in place for the next feature to
walk through. One kind of reach, a named service at a named address, is
also simpler to read, to list for the operator and to check.

**Independent Test**: read the declaration of every feature: none
declares a public host, and `schedule` declares no outside service.
From inside `schedule`, ask the core for a request to a web address:
it is refused and nothing is sent. The checks that list each feature's
ways out show none for `schedule`.

**Acceptance Scenarios**:

1. **Given** the declaration of `schedule`, **When** it is read,
   **Then** it names no outside service, no credential, no model
   purpose and no session.
2. **Given** code in `schedule`, **When** it asks the core to send a
   request anywhere, **Then** the core refuses it and nothing leaves.
3. **Given** every registered feature, **When** the checks over every
   feature run, **Then** each outside service declared is one service
   at one address, and none is "any public host".
4. **Given** a new feature that tries to declare any public host,
   **When** it is built, **Then** it does not build, because the core
   has no such thing to declare.
5. **Given** the operator's doctor and the list of each service's ways
   out, **When** they are read, **Then** they no longer name a watched
   page among what the gateway reaches.
6. **Given** the features that check an address is public before
   handing it on (`news`, a feed's address; the browser's site rules)
   and the egress port, **When** they run, **Then** they work as today:
   the rule for what is a public address stays, only the gateway's own
   request to one goes.

---

### User Story 3 - What the watcher left behind goes with it (Priority: P2)

Nothing of the watcher stays as a husk: no column of digests in the
schedules table, no kind of trigger nobody can make, no words about a
page changing in the tool list, the cards, the README, the
architecture document or the instructions for coding agents, no
example on the cards' gallery, no scripted conversation in the stub
that proposes one, no page in the fakes that exists only to be watched.
The decision that the gateway reads a watched page (ADR 0029, decision
6) is marked as replaced by the decision written with this spec, which
says why it went and what reads a page now.

**Why this priority**: sesh is built as if fresh (ADR 0043 d30): a
removed thing leaves no alias and nothing kept for an old row. A
reader of the code or the documents should not be able to tell a
watcher was ever there, except from the decision that removed it.

**Independent Test**: search the code and the current documents for
the watcher's names: none is found outside the old specs, the old
decisions and the new one. The schedules table has no digest column.
The stub's scripted conversations and the eval's tasks run with none
that watches a page, and every check passes.

**Acceptance Scenarios**:

1. **Given** the schedules table as a fresh install makes it, **When**
   it is read, **Then** it has no column for a page's digest, and the
   rights the gateway holds on the table name none.
2. **Given** the README's table of features and the architecture
   document, **When** they are read, **Then** `schedule` is described
   as running on a schedule, with no mention of a page changing, and
   the open item "schedules that start on an event" still stands.
3. **Given** the cards' gallery, **When** its pictures are drawn,
   **Then** there is no example of a schedule on a page, and the
   pictures that remain are unchanged but for that line.
4. **Given** ADR 0029, **When** it is read, **Then** decision 6 is
   marked as replaced, naming the new decision.
5. **Given** the whole set of checks, **When** it is run, **Then** it
   passes, the stack groups included.

---

### Edge Cases

- An agent that learned to pass a page to watch does so anyway: the
  call is refused as any call with an argument the tool lacks, in the
  gateway's words, and the agent can propose again with a time.
- A schedule stored with a watched page by an earlier build: sesh has
  no users and is built as if fresh, so none exists and nothing reads
  one; a stored trigger that is neither an interval nor a time of day
  is not a trigger, and such a row never runs, as an unreadable
  trigger never does today.
- A scheduled run reads a page that is down: the browser's read fails
  in the run, the agent says what happened or that there is nothing to
  tell, and the schedule's own count of failed runs works as today.
- A person asks to be told when a page changes: the agent can check it
  at times and tell them what it says, and can judge whether what it
  reads is worth telling. It cannot compare with what it read last
  time, since a scheduled run starts fresh and keeps nothing between
  runs; that is a limit of this change, named under Assumptions.
- The shortest interval a schedule may have, and every other limit the
  operator set for schedules, stay as they are.
- A site that turns the agent's browser away, or asks for a code sent
  to the person's phone, holds the run until the person answers, as in
  any run nobody is watching.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A schedule MUST start on a time only: every so many
  minutes, or at a time of day on chosen days. No schedule MUST be
  proposed, stored, shown or started on a page changing.
- **FR-002**: The gateway MUST NOT fetch, parse or keep a digest of any
  web page on a schedule's behalf.
- **FR-003**: Proposing a schedule MUST take no page to watch; a call
  that names one MUST be refused as any call with an unknown argument
  is, with nothing proposed and nobody asked.
- **FR-004**: `schedule` MUST declare no outside service, and the core
  MUST refuse it any request out.
- **FR-005**: The core MUST NOT offer "any host on the public internet"
  as a thing a feature can declare; every outside service a feature
  declares MUST be one service at one address. A feature that tries to
  declare a public host MUST fail to build.
- **FR-006**: The rule for what is a public address, and its use by the
  egress port, by the browser's site rules and by `news` before it
  hands a feed's address to its own service, MUST stay as it is.
- **FR-007**: The words an agent is handed for schedules, the card
  that asks for a schedule, the card that lists them, their fixtures
  and the gallery's pictures MUST hold nothing about a watched page.
- **FR-008**: The schedules table MUST hold no digest of a page, and
  the rights the gateway holds on it MUST name no such column.
- **FR-009**: Everything else about schedules MUST work as today: the
  ask before one starts with no standing rule, where results go, quiet
  hours, the end date and the offer to extend, the pause after failed
  runs in a row, skipping a time while earlier work is unfinished, a
  schedule that runs a recipe, cancelling, and the operator's commands.
- **FR-010**: The stub's scripted conversations, the fakes, the eval's
  tasks and the stack groups MUST hold nothing that watches a page, and
  what they proved of schedules otherwise MUST still be proved.
- **FR-011**: The README, the architecture document and its diagram if
  it names the watch, the instructions for coding agents and the
  operator's doctor MUST describe schedules and the gateway's ways out
  without a watched page. The README's open item on schedules that
  start on an event MUST stay open.
- **FR-012**: The decision MUST be recorded in an ADR written with this
  spec, which replaces ADR 0029's decision 6 and says that the only way
  from sesh to an arbitrary web page is the agent's browser through the
  egress port; ADR 0029 MUST be marked accordingly.
- **FR-013**: The checks that hold sesh's principles MUST gain one that
  fails if any feature declares a public host or if `schedule` declares
  any outside service.

### Key Entities

- **Schedule**: a standing request the person approved, started by the
  scheduler at its times. Its trigger is an interval or a time of day
  on chosen days; it holds no page and no digest.
- **Outside service**: what a feature declares it reaches outside
  sesh: one named service at one address, which the operator may set.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The gateway makes no request to a web page that an agent
  named: across every test and stack group, a site that records its
  requests hears from the gateway only through the egress port, on a
  browser's behalf.
- **SC-002**: Four features, not three, declare no reach of any kind
  outside sesh: `job`, `library`, `memory` and `schedule`; and no
  feature can declare any public host.
- **SC-003**: Every schedule a person could make on a time before this
  change can be made, approved, run, paused, extended and cancelled
  after it, with the same cards and the same words but for the missing
  line about a page.
- **SC-004**: A search of the code and the current documents finds no
  trace of the watcher outside old specs, old decisions and the new
  decision.
- **SC-005**: Every existing check passes, with the product smaller
  than before: no line of code is added but tests and the new check.

## Assumptions

- Each choice below is the default this draft takes; the owner is asked
  the ones that are his in the clarification session, and the pull
  request lists each with its alternatives.
- **The core's "any public host" goes too**: settled by the owner in
  the clarification session. The other answer considered was to keep
  it, unused, for a later feature to declare.
- **Nothing replaces the watcher in this change**: settled by the owner
  in the clarification session. A person who wants to know about a
  page gets a timed schedule in which the agent reads the page. A
  scheduled run starts fresh, and so does a job begun from a recipe, so
  neither can say what changed since last time; each can say what the
  page says now and judge whether that is worth telling. How schedules
  and jobs track updates or changes is its own topic, set apart by the
  owner. The other answers considered were to keep a short note of a
  schedule's last report in this change, and never to.
- **Feature events are apart.** The owner split them from this: their
  spec draft and his two answers on it are kept outside the repository
  for when a first use is chosen. The README's open item on schedules
  that start on an event stays open for them.
- No tool words are added to tell an agent how to watch a page with a
  timed schedule: a tool's words are carried on every turn, and the
  request the person approves says what to read.
- sesh has no users to move: no stored schedule is carried over and no
  old argument, column or name is kept (ADR 0043 d30).
- The egress port, the browser and `news` are not changed.
