# Feature Specification: Feature events: a feature says what happened, and others hear it

**Feature Branch**: `claude/project-thread-74ow1u`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23, in the sesh channel, after asking
which features reach only what sesh owns and finding that `schedule`
reaches any public web page to watch it: "It seems to me like schedule
should not have any outside reach"; "This is, I think, a security risk
at worst, and at best an architectural flaw"; then, to the suggestion
that a feature declares the events it can raise and does its own
checking with its own reach, while a schedule only says "when that
happens, do this": "Yes, I want features to be able to declare and
"broadcast" events. I'd also like them to be able to subscribe to
events. Some of our conversations mentioned this, and potentially some
of the recommendations from Gemini or Astra/chatgpt"; "There was an
open question about schemas"; and in this spec's thread: "I'd also like
to consider how this type of capability could lend itself team audit
log or other history/log type capability/feature", and "I'd even
consider if this information should be available to users and agents".
Earlier, 2026-12-22,
in his main channel: "Features should basically be able to broadcast
lifecycle events that can be subscribed to, so that other features or
the core can then do things. The schema of their payloads should be
declared"; "I think they're mostly quiet for now, and probably mostly
part of core. I could see browser events potentially using them
though?". The README lists, open, "schedules that start on an event"
(issue #68). What this spec holds: a feature declares the events it
broadcasts, each with the shape of what it carries, and the events it
subscribes to; the core checks every broadcast against its declared
shape and hands it, once the change behind it is kept, to the features
that subscribed; a schedule may start on any event a feature declares,
and no longer reads a web page itself; the watch of a page moves to a
feature that reads pages and becomes the first event; and what was
broadcast can be read back as a record.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A schedule starts when something happens, and reaches nothing itself (Priority: P1)

A person asks their agent to tell them when the town pool's opening
hours page changes. The agent proposes a schedule, as today, and the
person reads its card and says yes. What is different is who does what.
The schedule holds only "when this happens, do that": the event it
waits for, in the words of the feature that declares it ("when this
page changes"), what it is about (the page's address) and how often it
is checked. The feature that reads pages does the checking, with its
own reach, and keeps only a digest of the page's text. When the text
differs, it broadcasts that the page changed; the schedule hears it and
its run starts, once, exactly as a watched page's run starts today.
Nothing in `schedule` reaches outside sesh any more: its declaration
names no outside service, and the core refuses it any request out.

The same card and the same yes will serve any event a feature declares
later (new mail from someone, a calendar event about to start, a new
item in a feed): a schedule names the event, and the feature that owns
the service does its own checking. None of those is built here.

**Why this priority**: it is what the owner called a security risk at
worst and an architectural flaw at best. `schedule` is the only feature
allowed any public host, for a job that is not a schedule's. It is also
the README's open item, "schedules that start on an event".

**Independent Test**: with a page served by the tests and an agent
granted both features, propose a schedule on the page-changed event,
approve it, and pass the scheduler: the first check records the page
and starts nothing; an unchanged page starts nothing; a changed page
starts one run, whose result is posted as a schedule's is today. The
declaration of `schedule` names no outside service, and a request out
made from it is refused.

**Acceptance Scenarios**:

1. **Given** an agent granted `schedule` and the feature that reads
   pages, **When** it proposes a schedule that starts when a public
   page changes, **Then** the person is asked on a card that shows the
   event in its feature's words, the page's site, how often it is
   checked and what the agent will be asked each time, and nothing is
   watched until they say yes.
2. **Given** an approved schedule on a page, **When** the page is
   checked for the first time, **Then** the page is recorded and no run
   starts; **When** it is checked again unchanged, **Then** no run
   starts.
3. **Given** an approved schedule on a page, **When** the page's text
   has changed at a check, **Then** one run of the schedule starts, the
   agent is told the page changed with the request the person approved,
   and the result goes where the person chose.
4. **Given** a page that can't be read several times in a row, **When**
   the failures reach the limit the operator set, **Then** the schedule
   is paused and the person is told so in its chat, as today.
5. **Given** the declaration of `schedule`, **When** it is read,
   **Then** it names no outside service; **When** code in `schedule`
   asks the core for a request out, **Then** it is refused and nothing
   is sent.
6. **Given** an agent that is not granted the feature that declares an
   event, **When** it proposes a schedule on that event, **Then** it is
   refused in the gateway's words and the person is asked nothing.
7. **Given** a schedule on an event whose feature the agent is later no
   longer granted, **When** its next check would be due, **Then**
   nothing is checked, and the schedule is paused and says why.
8. **Given** a schedule cancelled, ended or paused, **When** its page
   would be checked, **Then** nothing is read for it.
9. **Given** an address that is not on the public internet, or one that
   carries a login, **When** a schedule on it is proposed, **Then** it
   is refused as today, in the words of the feature that reads pages.

---

### User Story 2 - A feature declares its events and broadcasts them (Priority: P1)

Whoever writes a feature lists, in its one declaration, the events it
can broadcast: each one's name, a line saying what it means, and the
shape of what it carries (its fields and what kind each is), with an
example. Inside an action, a piece of background work or its own timer,
the feature broadcasts one by giving the event and what it carries. The
core takes it only if that feature declared that event and what is
given fits the declared shape; anything else is refused there, loudly,
and nothing is broadcast. A broadcast belongs to the change that made
it: if the change is rolled back, the event never happened and nobody
hears it. An event is one person's: it carries its owner from the
change that made it, never from what it was given.

The shape of what an event carries is declared by the feature that
broadcasts it, beside the event, the way a feature declares an action's
arguments today. No list of every feature's events is kept in the core
or anywhere else: the core names no feature and no event.

**Why this priority**: it is the half of the capability everything else
stands on, and the open question about schemas is answered here.

**Independent Test**: with the test stack's own feature declaring an
event, broadcast it from an action: a broadcast that fits is taken, one
with a missing or extra field is refused and nothing is kept, one of an
event the feature never declared is refused, and one made in a change
that then fails leaves nothing behind.

**Acceptance Scenarios**:

1. **Given** a feature that declares an event and its shape, **When**
   it broadcasts that event with what fits the shape, **Then** the
   event is kept with the change and handed on once the change is kept.
2. **Given** the same feature, **When** it broadcasts with a field
   missing, a field of the wrong kind or a field it never declared,
   **Then** the broadcast is refused, the change it was part of fails
   as any refusal does, and nothing is handed on.
3. **Given** a feature, **When** it broadcasts an event it did not
   declare, or one another feature declared, **Then** it is refused.
4. **Given** a change that broadcasts and then fails, **When** it is
   rolled back, **Then** no subscriber ever hears the event.
5. **Given** two people's agents doing the same thing, **When** each
   causes an event, **Then** each event is its own person's, and no
   subscriber acting for one person is handed the other's.
6. **Given** the registry of features, **When** the checks over every
   feature run, **Then** every declared event has a name of its
   feature's, words, a shape and an example that fits its shape, and no
   two events share a name.
7. **Given** what an event carries is larger than the bound the core
   sets, **When** it is broadcast, **Then** it is refused.

---

### User Story 3 - A feature subscribes, and hears each event once the change is kept (Priority: P1)

A feature lists, in its declaration, the events it subscribes to and
what it does on each. When an event has been broadcast and its change
is kept, the core hands it to each subscriber on its own: in that
subscriber's own unit of work, for the same person, as the core acting
for them, never as the agent. A subscriber that fails is tried again
later, each wait longer than the last, and past a limit its delivery is
marked stuck, shown to the operator's doctor and left; the others are
not held up by it and the change that broadcast is never undone by it.
A delivery may come more than once, so each carries a number of its
event that a subscriber can tell a repeat by.

A subscriber does quiet work: it reads and writes its own rows, adds
its own background work, and may say something (a note, a card, a
notification of its own). It asks the person nothing, changes nothing
outside sesh and is handed no other feature's rows. What a schedule
does on its event is this kind of work: it marks itself due, and the
scheduler starts its run as it starts any other.

A subscriber is handed an event only for a person whose agent is
granted both features. A subscription to an event whose feature is not
part of this install is simply never fired. A feature that hears an
event may broadcast one of its own, to a depth the core bounds, so one
event cannot set off an endless chain.

**Why this priority**: broadcasting is worth nothing until something
hears it, and how it is heard (after the change, each on its own, tried
again) is what makes it safe to build on.

**Independent Test**: with two test features, one broadcasting and one
subscribed, make the change: the subscriber's work is done after the
change is kept and not before; with the subscriber made to fail twice,
it is tried a third time and succeeds while a second subscriber was
served at once; with it made to fail every time, its delivery ends
stuck and the doctor's report names it; with the agent not granted the
subscriber, nothing is delivered.

**Acceptance Scenarios**:

1. **Given** a feature subscribed to another's event, **When** the
   event's change is kept, **Then** the subscriber's handler runs for
   that person, with what the event carried, after the change and never
   inside it.
2. **Given** two subscribers to one event, **When** one fails, **Then**
   the other's work is done and kept, and the failed one is tried again
   later without the other hearing the event again.
3. **Given** a subscriber that keeps failing, **When** its tries pass
   the limit, **Then** its delivery is marked stuck, the operator's
   doctor shows it, and nothing else is affected.
4. **Given** the gateway stops between a change being kept and its
   event being delivered, **When** it starts again, **Then** the event
   is delivered.
5. **Given** a person whose agents are not granted the subscribing
   feature, **When** an event of theirs is broadcast, **Then** that
   subscriber hears nothing of it.
6. **Given** a subscriber's handler, **When** it returns anything but
   informing effects (an ask, a login, a session), **Then** that is
   dropped, as a hook's is today.
7. **Given** a subscriber that broadcasts in answer to an event, and a
   chain of such answers, **When** the chain passes the depth the core
   allows, **Then** the next broadcast is refused and recorded, and the
   chain ends.
8. **Given** a subscription to an event no feature in the install
   declares, **When** the gateway starts, **Then** it starts, and that
   subscription never fires.
9. **Given** every feature's declaration, **When** the checks over
   every feature run, **Then** each subscriber can read the declared
   example of each event it subscribes to, so a broadcaster that
   changes a shape breaks a check, not a running install.

---

### User Story 4 - An event about one thing: a feature is told what to watch (Priority: P2)

Some events only happen if someone looks: a page does not say it
changed, something has to read it. A feature declares such an event as
one that is watched: besides what it carries, it declares what a
watcher names (for a page, its address and how often to check). A
subscriber asks the core to watch one thing for it; the core checks
what was named against the declared shape and tells the feature that
owns the event. That feature keeps the list of what it is watching for
each person, checks each on its own timer with its own reach, and
broadcasts for the watchers of exactly that thing. When a watcher stops
(a schedule is cancelled, ended or paused), the watch is taken away and
the feature stops checking. A check that fails is told to the watcher
too, as a count of failures in a row, so the watcher can decide what to
do; what the service said is not passed on.

**Why this priority**: it is what lets the page watch move, and what
mail, calendar and feed events will use. A plain event (story 2) is
useful without it.

**Independent Test**: with the test stack's feature declaring a watched
event, ask for a watch of one thing from a second feature: the first
lists it among what it watches for that person; a broadcast about that
thing reaches the watcher and a broadcast about another does not;
taking the watch away empties the list; a failed check reaches the
watcher as a count.

**Acceptance Scenarios**:

1. **Given** a watched event, **When** a subscriber asks to watch a
   thing that fits the declared shape, **Then** the event's feature
   sees that thing among what it watches for that person.
2. **Given** a thing named that does not fit the declared shape, or
   that the event's feature refuses (an address that is not public),
   **When** the watch is asked for, **Then** it is refused in that
   feature's words and nothing is watched.
3. **Given** two watches of different things, **When** the feature
   broadcasts about one, **Then** only that thing's watcher hears it.
4. **Given** a watch taken away, **When** the feature next lists what
   it watches, **Then** the thing is gone and nothing is checked for
   it.
5. **Given** a check that fails, **When** the feature says so, **Then**
   the watcher is told how many checks have failed in a row and nothing
   of why.
6. **Given** the limits the operator set (how often a thing may be
   checked at the least, how many watches a person may have), **When**
   a watch would pass one, **Then** it is refused.

---

### User Story 5 - What happened can be read back (Priority: P2)

Every event that was broadcast is kept for a while as a record: which
feature said it, its name, when, for whom, and what it carried. The
operator can list a person's events (`sesh events list <owner>`), by
feature, by name and by time, and can see which deliveries are waiting
or stuck. The audit log is not replaced and not fed by events: it still
records a change before it acts, and an event exists only after its
change is kept. It gains what it needs to stay whole: a row for each
event broadcast and for each delivery that ended stuck, naming the
event and counting its fields, never holding what it carried.

Because every event passes one place and is kept in one record, a later
feature can give the person their own history ("what my agent did
today") by subscribing to events, without the core or any other feature
changing. That page is not built here.

**Why this priority**: the owner asked that this capability be
considered for an audit log or another history or log feature. A record
the operator can read is the smallest thing that makes that real and is
needed anyway to find a delivery that is stuck.

**Independent Test**: broadcast three events for one person and one for
another; list the first person's events: three, newest first, none of
the other's; filter by name; after the retention time passes and
housekeeping runs, they are gone. The audit log holds one row for each
broadcast with no field's content.

**Acceptance Scenarios**:

1. **Given** events broadcast for a person, **When** the operator lists
   that person's events, **Then** each shows its feature, name, time
   and what it carried, newest first, and no other person's.
2. **Given** a delivery that is stuck, **When** the operator lists
   deliveries or runs the doctor, **Then** it is shown with its event,
   its subscriber and how many times it was tried.
3. **Given** an event older than the retention time, **When**
   housekeeping runs, **Then** it and its finished deliveries are
   removed; one with a delivery still waiting is kept until that ends.
4. **Given** an event broadcast, **When** the audit log is read,
   **Then** it holds a row naming the event and its feature, with no
   content of what it carried.
5. **Given** the audit log can't be written, **When** a feature would
   broadcast, **Then** the failure is counted and logged as every lost
   audit row is today, and the broadcast is not silently unrecorded.

---

### Edge Cases

- A feature broadcasts the same event twice in one change: both are
  kept and delivered, in the order made.
- A subscriber's handler takes longer than the time the core allows a
  piece of background work: it is ended, counted as a failure and tried
  again, as deferred work is today.
- The feature that owns a watched event is removed from the install
  while watches exist: nothing checks them; a schedule on one pauses at
  its next pass and says the event is no longer there.
- Two schedules of one person watch the same page: the page is read
  once at each check and both hear a change.
- A page changes, and the run it started fails: the change is not lost;
  the schedule runs for it again at its next check, as today, until it
  succeeds or pauses after failures in a row.
- An event arrives for a schedule that is paused or whose last run's
  work is unfinished: it is counted as skipped, as a time is today.
- An event is broadcast by the core acting for a person while none of
  that person's agents is granted any subscriber: it is kept as a
  record and delivered to nobody.
- What an event carries names an address: it is shown on a card only by
  its site, and in the audit log only by its host, as addresses are
  today.
- An event carries words someone outside wrote (a page's title): they
  are data wherever they go, shown through the one escape on a card and
  handed to an agent only inside a run, under the core's heading for
  content it did not write; they are never an instruction and never a
  label, a button or a link.
- An agent tries to broadcast or subscribe by a tool: there is no such
  tool. An agent hears of an event only through a schedule its person
  approved.

## Requirements *(mandatory)*

### Functional Requirements

**Declaring and broadcasting**

- **FR-001**: A feature MUST be able to declare, in its one
  declaration, the events it broadcasts; each has a name unique within
  the feature, a line of fixed words saying what it means, the shape of
  what it carries and an example that fits the shape.
- **FR-002**: The shape of what an event carries MUST be declared by
  the feature that broadcasts it, beside the event. The core and no
  shared list hold any feature's events by name.
- **FR-003**: A feature MUST be able to broadcast a declared event from
  an action, from its background work and from its own timer. The core
  MUST refuse a broadcast of an event that feature did not declare, one
  whose content does not fit the declared shape exactly (a missing
  field, an undeclared field, a wrong kind), and one larger than the
  core's bound.
- **FR-004**: A broadcast MUST be kept in the same unit of work as the
  change that made it and MUST NOT be handed to any subscriber unless
  that change is kept.
- **FR-005**: An event MUST belong to one person, taken from the unit
  of work that made it and never from what it carries, and MUST only be
  delivered and read for that person.
- **FR-006**: No tool, card or command MUST let an agent broadcast an
  event or subscribe to one.

**Subscribing and delivery**

- **FR-007**: A feature MUST be able to declare the events it
  subscribes to, each with what it does on hearing one. A subscription
  names an event by the name its feature declared; the subscribing
  feature is built without the broadcasting one.
- **FR-008**: The core MUST hand each kept event to each subscriber
  separately, in that subscriber's own unit of work, for the event's
  person, as the core acting for them. One subscriber's failure MUST
  NOT affect another's delivery or the change that broadcast.
- **FR-009**: A delivery that fails MUST be tried again later with a
  growing wait, and after a bounded number of tries MUST be marked
  stuck, reported to the operator's doctor and not tried forever.
  Deliveries MUST survive a restart of the gateway.
- **FR-010**: A delivery MAY arrive more than once; each MUST carry its
  event's own number and time, so a subscriber can tell a repeat and an
  older event from a newer one. No order between different events is
  promised.
- **FR-011**: A subscriber MUST be handed an event only for a person
  with an agent granted both the broadcasting and the subscribing
  feature. A subscription to an event no installed feature declares
  MUST never fire and MUST NOT stop the gateway starting.
- **FR-012**: A subscriber's handler MUST be limited to its own rows,
  its own background work and informing effects (a note, a card, a
  file, a notification); an ask, a login, a session or a change outside
  sesh from it MUST be dropped or refused.
- **FR-013**: A broadcast made while handling an event MUST carry one
  more than that event's depth; past the depth the core allows (3) it
  MUST be refused and recorded.
- **FR-014**: The checks over every feature MUST prove, for each
  subscription whose event is in the registry, that the subscriber
  reads that event's declared example; and for every event, that its
  example fits its shape.

**Watched events**

- **FR-015**: A feature MUST be able to declare an event as watched,
  with the shape of what a watcher names. A subscriber MUST be able to
  ask the core to watch one thing for it and to take that watch away;
  the core MUST check what is named against the declared shape and let
  the event's feature refuse it in its own words.
- **FR-016**: The event's feature MUST be able to read what it is
  watching for a person, broadcast about one watched thing so that only
  that thing's watchers hear it, and say that a check failed, which the
  watchers hear as a count of failures in a row and nothing else.
- **FR-017**: A watch MUST belong to one person and one agent, and MUST
  be honoured only while that agent is granted both features.

**The schedule and the page watch**

- **FR-018**: `schedule` MUST declare no outside service, and the core
  MUST refuse it any request out.
- **FR-019**: A schedule MUST be able to start on any watched event a
  feature the agent is granted declares, in place of a time. Its card
  MUST show the event in its feature's own declared words and what is
  watched in the way that feature declares it is shown. It always asks
  the person, with no standing rule, as a schedule does today.
- **FR-020**: Reading a public page to see whether it changed MUST move
  to a feature that reads pages [the web feature, unless the owner
  chooses another], which declares the page-changed event, checks each
  watched page with its own reach under the same rules as today (a
  public address only, no login, no redirect followed, no page script,
  only a digest of its text kept) and broadcasts when the text differs
  from the last check. The first check of a page broadcasts nothing.
- **FR-021**: What a person sees and can do with a schedule on a page
  MUST stay as today: how often it is checked within the operator's
  least interval, one run for one change, a failed run's change found
  again, a pause after failures in a row said in its chat, and its
  place on the schedules card.
- **FR-022**: A schedule on an event MUST pause, and say why, when the
  event's feature is no longer granted to its agent or no longer part
  of the install.

**The record**

- **FR-023**: Every event broadcast MUST be kept as a record (feature,
  name, person, time, depth, what it carried) for a retention time the
  operator can set (30 days unless they say otherwise), then removed by
  housekeeping once none of its deliveries is waiting.
- **FR-024**: The operator MUST be able to list a person's events and
  their deliveries, filtered by feature, name and time, and the doctor
  MUST report stuck deliveries.
- **FR-025**: The audit log MUST hold a row for each event broadcast
  and for each delivery that ended stuck, naming the event, its feature
  and its subscriber, with a summary of what it carried made by the
  audit log's own rule and never its content. The audit log's own
  writes for changes MUST stay as they are.
- **FR-026**: What an event carries MUST NOT hold a secret, a token or
  a credential; the checks over every feature MUST refuse a declared
  shape with a field named as one.

**Keeping the rules**

- **FR-027**: The core MUST name no feature and no event of a feature;
  a feature MUST be built without any other feature. The checks that
  hold this today MUST pass unchanged or be extended to cover events.
- **FR-028**: Words written outside sesh that an event carries MUST be
  treated wherever they go as content sesh did not write: never an
  instruction, a label, a button or a link.
- **FR-029**: The hooks a feature may attach to today (before a turn,
  before and after a call, session start, after a turn, housekeeping)
  MUST stay as they are; this change adds events beside them.
- **FR-030**: The decision MUST be recorded in an ADR written with this
  spec, and the architecture document, the vocabulary and the agent
  instructions MUST say what an event, a subscription and a watch are.

### Key Entities

- **Event**: something a feature says happened to one person's things.
  Declared by one feature: a name, fixed words, the shape of what it
  carries, an example. Either plain or watched.
- **Broadcast**: one happening of an event: its feature and name, its
  person, its time and number, its depth, what it carried. Kept with
  the change that made it.
- **Subscription**: a feature's declared interest in an event by name,
  with what it does on hearing one.
- **Delivery**: one broadcast on its way to one subscriber: waiting,
  done or stuck, with its tries.
- **Watch**: a subscriber's standing request, for one person and agent,
  to be told of a watched event about one named thing; held by the core
  and read by the event's feature.
- **Record**: the kept broadcasts and deliveries, readable by the
  operator for a retention time.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: `schedule` reaches nothing outside sesh: its declaration
  names no outside service, and no feature but the one that reads pages
  may reach an arbitrary public host.
- **SC-002**: A person can still be told when a public page changes,
  with the same card, the same yes and the same result as before, and
  nothing they could do with a watched page before is lost.
- **SC-003**: A new kind of "when this happens" (new mail, a feed item,
  a calendar event) needs changes only in the feature that owns that
  service: none in `schedule` and none in the core.
- **SC-004**: An event is never heard for a change that was not kept,
  and every event of a kept change is delivered to every granted
  subscriber or shown as stuck: none is silently lost, including across
  a restart.
- **SC-005**: One failing subscriber delays no other subscriber's
  delivery by more than one pass of the background worker.
- **SC-006**: The operator can answer "what happened for this person,
  and was it heard?" from one command, for the last 30 days.
- **SC-007**: A broadcaster that changes the shape of an event, or a
  subscriber that expects a field that is not there, fails the checks
  before it can be merged.
- **SC-008**: Every existing check passes: the core names no feature, a
  feature names no other, every feature conforms, and every stack group
  is green.

## Assumptions

- Each choice below is the default this draft takes; the owner is asked
  the ones that are his in the clarification session, and the pull
  request lists each with its alternatives.
- **Schemas**: the open question found is who holds the shape of what
  an event carries. One reviewer (ChatGPT, 2026-12-23, as summarised in
  the owner's main channel) suggested one closed list of events in the
  core; the owner had said features declare their own events and
  payload schemas. This draft takes the owner's: declared by the
  feature, checked by the core. A subscriber cannot use the
  broadcaster's own type, since a feature is built without any other;
  it reads the fields it needs, and the checks over every feature prove
  it can read the declared example.
- **Who reads pages**: the web feature, which already goes to the web
  for search. The page is still fetched by the gateway, under the same
  rules as today; moving the read into the agent's browser, so that the
  gateway never fetches or parses a page, is a later change inside the
  feature that owns the event and changes nothing in `schedule`.
- **Who subscribes**: features only. The core broadcasts and subscribes
  to nothing here, and today's hooks stay. An agent hears of an event
  only through a schedule its person approved.
- **What a subscriber may do**: quiet work, as the owner said on
  2026-12-22 ("mostly quiet for now"). A schedule's run starting on its
  event is the schedule's own work, approved by the person on its card.
- **Delivery**: after the change is kept, at least once, tried again as
  deferred work is today, with no order promised between events.
- **The record and the audit log**: events are a record of what
  happened after the fact; the audit log is written before a change
  acts and stays the one proof of who did what. Events feed a history,
  not the audit log.
- **Who reads the record**: the operator, here. The owner asked that
  the person and their agent be considered as readers too; that is his
  choice, asked in the clarification session. If either reads it, the
  person reads only their own events on a card, and an agent reads only
  its own person's, of features it is granted, as a read that passes
  the gate like any other, with what an event carries handed over as
  content sesh did not write.
- **First events**: only the page-changed event is real here; the test
  stack's features declare events to prove the rest. Mail, calendar,
  feed and browser events (a finished download, a sign-in needed) come
  later, each in its feature.
- **A question a feature answers** (who the person knows, `cx.known`):
  a question needs an answer at once and an event does not wait for
  one, so they are not one mechanism. They share how they are declared
  (a name, a shape, by the feature that owns it, used by others only
  through the core); that follow-up stays its own spec.
- sesh has no users to move: a schedule on a page made before this
  change is not carried over, and no old argument, table or name is
  kept (ADR 0043 d30).
