# Feature Specification: The runs group: one place decides which runs an agent is in, and its jobs run side by side

**Feature Branch**: `claude/project-thread-6kyjm8`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23, in the sesh channel: "Can we start
both as tasks?", of the crate move and this, the runs group, which he
had settled earlier that day in the architecture review of main
(findings 4, 5 and 9): "Yes" to each of its five questions, then "I
also want to make sure parallel jobs can be run simultaneously, if this
is not already true, and if it fits into the scope we're talking
about", then, to the three questions on that, "Yes but default to 3".
What he settled: one part of the gateway decides which runs an agent is
in (a chat claims the agent, its background runs give way, and the chat
waits to be woken; the chat listener's own lock and the scheduler's own
note of who is running go; what is stored stays the one truth); waits
are woken, not asked again on a timer; one gate call runs the whole
gate around a tool call, for every way a call is made; the scheduler
has one loop, which the tests drive, so what a restart or a broken run
leaves behind is tested; and an agent may run several background runs
at once, up to a limit the operator sets, 3 unless they say otherwise,
with a chat making all of them give way and no new locking between
jobs unless a real clash shows. It is built after the turn module
(specs/114), which has landed.

## Clarifications

### Session 2026-12-23

Asked and answered in the owner's absence, from what he settled in the
review, ADR 0100 and the code on main. None changes what he settled;
each is a choice his answers leave open, listed again under "Choices
for the owner" in the pull request, and he can overturn any.

- Q: Is the limit one number for the whole install or one for each
  agent, and what may it be? → A: One number for the install, in sesh's
  settings file, 1 to 8, 3 when unset. He asked for "a limit" with a
  default; nothing yet needs one for each agent. The top is 8 because
  each run holds a place on the one model and on the gateway's
  database, and no home server gains from more; 1 gives back today's
  behaviour (FR-007, FR-008).
- Q: May one job, or one schedule, have two runs in progress at once
  when its agent has places free? → A: No. A job's source says its step
  is due on every pass, and until now only "one run per agent" kept a
  second sitting from starting beside the first. One piece of work has
  one run at a time; the places are for different pieces of work
  (FR-009).
- Q: What happens to a call that names no run when its agent has
  several runs in progress? → A: It is refused in the gateway's words
  and nothing is run. Today such a call goes to the agent's one run in
  progress; with several, picking one would count a call, and maybe
  make a change, in a run that never made it. The agent's runtime names
  the run on every call, so this is met only by a client that leaves it
  out (FR-012).
- Q: An agent has one browser. What happens when two of its background
  runs want it at the same moment? → A: One run uses it at a time.
  Another run's call waits as a call waits today while the person is in
  control of the browser, is woken when it is free, and past that wait
  is told in the gateway's words that nothing was done. The owner said
  to add a lock between jobs "only if a real clash shows"; this is the
  one that shows without running anything: two runs driving one page
  would each act on the other's page. The other choice, no hold at all,
  is listed for him (FR-015).
- Q: Does the eval's own gateway run several background runs at once?
  → A: No, one at a time. Its harness plays the runtime of one run at
  a time; a second run started beside it would spend its time limit
  waiting for the harness. The eval measures the model, not how many
  runs go at once (FR-016).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An agent's jobs run side by side (Priority: P1)

A person has three things going with their agent: a job sorting their
contacts, a job gathering the week's school letters, and a schedule
that checks a ferry timetable every morning. Today these take turns:
one background run of an agent at a time, so a long job holds up
everything else that agent has to do. Now up to three of them are in
progress at the same time. A fourth thing that comes due waits until
one of the three has ended. Each piece of work still goes one sitting
at a time: a job's next sitting never starts while its last one is
still going. The operator can set the number for their install,
including back to one at a time, in the same file where they set every
other limit.

**Why this priority**: it is what the owner asked to be sure of. A
person's errands should not queue behind each other when the server
can do several.

**Independent Test**: with four different pieces of work due for one
agent and a runtime that holds each turn open, run one pass of the
scheduler: three runs are in progress at once and the fourth has not
started; end one, pass again, and the fourth starts. With the limit set
to 1, one runs at a time, as today.

**Acceptance Scenarios**:

1. **Given** an install with the limit unset and three different pieces
   of work due for one agent, **When** the scheduler passes, **Then**
   all three runs are in progress at the same time.
2. **Given** three background runs of an agent in progress, **When** a
   fourth piece of work comes due, **Then** it does not start until one
   of the three has ended, and then it starts at the next pass.
3. **Given** a job whose sitting is in progress, **When** the scheduler
   passes and the job's source says its step is due, **Then** no second
   run of that job starts.
4. **Given** the operator set the limit to 1, **When** two pieces of
   work are due for one agent, **Then** one runs and the other waits,
   as before this change.
5. **Given** the operator set the limit to 0 or to 9, **When** the
   stack is started, **Then** it is refused with a message that names
   the setting and its bounds, and nothing starts.
6. **Given** two agents, each with work due, **When** the scheduler
   passes, **Then** each agent's runs start whatever the other is
   doing, as today.

---

### User Story 2 - A chat comes first, from one place that decides (Priority: P1)

The person writes to their agent while it has background runs going.
Every one of those runs makes way: the gateway drops its request to the
agent's runtime, the run ends as "made way" (nothing is posted for it,
a job's step is not counted as a try, and a change it had asked the
person about still waits for their answer), and the chat starts as soon
as the last of them has stopped. The chat is woken at that moment; it
does not look again every quarter of a second. While the chat is
waiting or going, no background run of that agent starts. A second
message to the same agent, sent while the first is still being
answered, waits its turn as today.

Behind this is one part of the gateway that is asked, by the chat
listener, by the test stack's chat route and by the scheduler alike,
whether an agent may start a run, and that alone gives a run its place.
None of them keeps its own note of who is running. What is stored about
runs in progress is the only truth: a restart forgets nothing that
mattered, and two parts of the gateway can't disagree.

**Why this priority**: it is finding 4. Three places each kept their
own idea of whether an agent was busy (the chat listener's lock, the
scheduler's list of runs going, the stored rows), and the chat waited
by asking four times a second. With several background runs per agent,
three ideas of "busy" would be three chances to get it wrong.

**Independent Test**: with three background runs of an agent held open
by a fake runtime, start a chat: all three end as made way, the chat's
run starts, and between the last run's end and the chat's start no
timer of the gateway's fired. While the chat is going, a pass of the
scheduler starts nothing for that agent, and a second chat's turn
starts only after the first one's run has ended.

**Acceptance Scenarios**:

1. **Given** three background runs of an agent in progress, **When**
   the person sends a message to that agent, **Then** each of the three
   ends as made way, nothing is posted for any of them, and the chat's
   turn starts once the last has ended.
2. **Given** a chat waiting for its agent's background runs to stop,
   **When** the last one ends, **Then** the chat starts because it was
   woken, not because it asked again on a timer.
3. **Given** a chat waiting for or holding an agent, **When** the
   scheduler passes with work due for that agent, **Then** no run
   starts for it; work due for other agents starts.
4. **Given** a chat of an agent in progress, **When** a second message
   for that agent arrives, **Then** its turn starts after the first
   chat's run has ended, and both are answered.
5. **Given** a chat waiting for a background run that does not stop,
   **When** the wait passes the time a chat waits today, **Then** the
   chat is refused in the same words as today and the run is left
   alone.
6. **Given** a job's sitting that made way for a chat, **When** the
   chat has ended, **Then** the job's step runs again at a later pass
   and the sitting that made way did not count as a try, as today.
7. **Given** the gateway restarts with a chat and background runs in
   progress, **When** it is up again, **Then** which runs an agent is
   in is read from what is stored, the runs a restart cut off are ended
   as today, and nothing remembers a run that is no longer there.

---

### User Story 3 - Every tool result is read the same way (Priority: P2)

An agent's call can reach the gateway four ways: a tool called
directly, a script the agent sent, a call that script makes, and the
one call of a run that has no model (a job's wait that looks). Each
result passes the gate before the agent reads it: its place in the
sitting, its label (failed, asked, empty, repeat, cut or none), what it
read noted for the reply's links, and the gateway's own lines first.
Today that is written out by hand at each of the four places, and they
have drifted: only a direct call drops a line it was already told, only
a direct call works out whether the result was cut to fit, a run's own
look notes nothing it read, and the rule for a refused call of the tool
that takes long work is written out in two places. Now one call does
all of it for every caller, so the same call with the same result reads
the same whichever way it came.

**Why this priority**: it is finding 5. The gate is what keeps a small
model from looping or inventing a result; four copies of it are four
places for a rule to be missing.

**Independent Test**: make the same call with the same result directly,
from a script and as a run's own look: the label, the record of the
call and the gateway's lines are the same each time; a result cut to
its room is labelled cut; a line the agent was already told comes once
each way.

**Acceptance Scenarios**:

1. **Given** a read that finds nothing, **When** it is made directly,
   by a script's call, or as a run's look, **Then** it is labelled
   empty and carries the same line each way.
2. **Given** a result that is cut to the room an agent's results
   have (a direct call's, a script's reply), **When** it comes back,
   **Then** it is labelled cut and says only the first part is shown;
   a result nothing cuts (a script's own call, which the script reads
   whole, and a look) is not, and one rule decides both.
3. **Given** a call whose outcome tells the agent the same thing twice,
   **When** it comes back any of the ways, **Then** the agent reads it
   once.
4. **Given** a refused call of the tool that takes long work, **When**
   it comes back any of the ways, **Then** its answer is the gateway's
   own line and carries no failed label, as today, from one rule.
5. **Given** any of the four ways, **When** the sitting's calls are
   closed, **Then** the call is answered with the closed line, kept as
   closed and not made, as today.
6. **Given** a script in a job's sitting with a budget of its own,
   **When** its calls are made, **Then** they take no place among the
   sitting's calls, as today: what differs between callers is what
   they are, never which steps the gate runs.

---

### User Story 4 - The gateway waits by being woken (Priority: P2)

Several parts of the gateway wait for something another part does: a
chat for its agent's background runs to stop, background model work
(such as reading a file a person sent) for every chat to finish, a
chat's reply for the cards its calls deliver, a waiting call for the
person's new ask to be pointed at. Today each of these looks again on a
timer: ten times, four times or twice a second. On a small home server
that is steady work for nothing, and it adds up to a quarter of a
second to every wait. Now each is woken when what it waits for
happens. A slow look, every few seconds, stays only as a guard against
a wake-up that was missed.

**Why this priority**: it is the other half of finding 4. It makes the
chat's start prompt and the idle server quiet; nothing a person does
changes otherwise.

**Independent Test**: hold a chat's run open and start background model
work: it does not go on; end the chat, and it goes on at once, having
read what is stored no more than a handful of times however long it
waited. Deliver a card during a streamed reply: it reaches the chat
without waiting for a timer.

**Acceptance Scenarios**:

1. **Given** background model work waiting for chats to finish,
   **When** the last chat's run ends, **Then** the work goes on at
   once, and while it waited it did not look ten times a second.
2. **Given** a streamed reply during which a call delivers a card,
   **When** the card is delivered, **Then** the chat is sent it then,
   not at the next half second.
3. **Given** a wake-up that never arrives (a fault), **When** a few
   seconds pass, **Then** the waiting part looks once and carries on if
   it can: nothing waits for good.

---

### User Story 5 - The scheduler the tests drive is the one that runs (Priority: P3)

The scheduler has two ways to make a pass today. The gateway runs one:
it starts what is due and waits for none of it. The tests, and the test
stack's route the eval uses, run the other: it starts what is due and
waits for each run to end. So the code that handles a run breaking, and
the code that picks up after a restart, are in the pass nobody tests.
Now there is one pass. The tests drive it, with a way to wait for what
a pass started that changes nothing about how the pass runs, and what
happens when a run breaks while its agent's other runs go on is tested.

**Why this priority**: it is finding 9. It changes nothing a person
sees, and it is what lets the other four stories be trusted.

**Independent Test**: the scheduler has one pass in its code and no
test calls another; a test makes a run break the gateway's own code
while two other runs of the same agent are in progress: the broken run
ends failed as interrupted, its source is told, and the other two go on
and end as they would have.

**Acceptance Scenarios**:

1. **Given** the gateway's code, **When** it is searched for the
   scheduler's passes, **Then** there is one, and every test of the
   scheduler, the schedule feature and the job feature drives it.
2. **Given** three runs of an agent in progress, **When** one of them
   breaks the gateway's own code, **Then** that run ends failed as
   interrupted and its source is told, and the other two are not
   touched.
3. **Given** runs in progress when the gateway stops, **When** it
   starts again, **Then** each ends failed as interrupted, each source
   is told, none is run again, and a test shows it through the same
   code the gateway runs.
4. **Given** the test stack's route that hands a background run to the
   eval's harness, **When** it is asked for a run, **Then** it makes
   the gateway's own pass and answers as today.

---

### Edge Cases

- **A chat arrives just as a background run is starting.** Whichever
  claimed the agent first, under the agent's stored lock, has it. A run
  that got in first is asked to make way like any other; one that had
  not yet claimed its place does not start while the chat waits.
- **The same piece of work is due twice** (a job whose sitting is
  still going, a schedule whose last run has not ended, an answer's
  follow-up for a job that is in a sitting). It never has two runs at
  once; the second waits for a later pass.
- **More is due than there are places.** Answers' follow-up runs go
  first, then what each source says is due, in the order it gives it,
  as today; the rest wait.
- **The limit is lowered while runs are going.** No run is stopped for
  it; nothing new starts for that agent until it is under the new
  limit.
- **A call names no run while its agent has several in progress.** It
  is not guessed into one of them: it is refused in the gateway's words
  and nothing is run. With one run in progress it is that run's, as
  today.
- **Two of an agent's runs want its browser at the same moment.** The
  agent has one browser. One run uses it at a time; another run's call
  waits, as it waits while the person is in control of the browser, and
  if the wait runs out it is told so in the gateway's words and nothing
  is done.
- **Two of an agent's runs change the same thing.** Nothing new guards
  it: every change still asks the person or follows their standing
  rule, and a contact change still carries the mark of a fresh read.
- **A run breaks while others of its agent are going.** Only that run
  is ended.
- **One model serves them all.** On a single local model three runs
  share it and each is slower; a run's time limit is unchanged, so more
  sittings may be cut short and taken up again. The operator can lower
  the limit.
- **The person closes the chat app while their chat is still waiting.**
  The chat stops waiting. Runs that already made way for it stay ended
  and run again later, as today.
- **A wake-up is missed.** The slow look catches it within a few
  seconds.
- **Results of several runs are ready together.** They are posted
  oldest first, as today.

## Requirements *(mandatory)*

### Functional Requirements

**Which runs an agent is in**

- **FR-001**: One part of the gateway MUST decide, for each agent,
  which runs it is in. It alone gives a chat's run or a background run
  its place, and the chat listener, the test stack's chat route and the
  scheduler MUST all ask it. None of them may keep its own note of
  which agent is running what.
- **FR-002**: What is stored about runs in progress, read under the
  agent's stored lock, MUST be the only truth about which runs an agent
  is in. In memory the gateway may keep only who is waiting to be
  woken.
- **FR-003**: A chat's turn MUST start only when its agent has no run
  in progress, a chat's or a background one. One chat of an agent goes
  at a time; a second waits its turn.
- **FR-004**: A chat that waits MUST make every background run of its
  agent give way, and no other agent's. Each ends as a run that made way does today
  (specs/104): its request to the runtime is dropped, nothing is posted
  for it, a job's step is not counted as a try, what it had listed is
  put to the person, and a change it had asked for still waits.
- **FR-005**: While a chat waits for or holds an agent, no background
  run of that agent may start. A background run that finds a chat
  already waiting when it would ask the runtime MUST give way without
  asking it.
- **FR-006**: A chat MUST wait for its agent's background runs no
  longer than a chat waits today (a run's time limit and five
  seconds), and then be refused in today's words. Behind another chat
  of the same agent it waits without a limit, as today.

**Several background runs at once**

- **FR-007**: An agent MAY have several background runs in progress at
  once, up to a limit the operator sets for the install in sesh's
  settings file. Unset, the limit is 3. It may be 1 to 8; any other
  value is refused before anything starts, in words that name the
  setting and its bounds.
- **FR-008**: With the limit at 1 the gateway MUST behave as it did
  before this change: one background run of an agent at a time.
- **FR-009**: One piece of work (one job, one schedule, and an answer's
  follow-up for either) MUST never have two runs in progress at once.
- **FR-010**: When more is due for an agent than it has places, the
  order MUST be today's: answers' follow-up runs first, then what each
  source says is due in the order it gives it. What is left waits for a
  later pass.
- **FR-011**: One agent's runs MUST NOT hold up another agent's, as
  today.
- **FR-012**: Each call an agent makes MUST be counted in, and checked
  against, the run it names. A call that names no run is its agent's
  run in progress when there is exactly one; when there are several it
  MUST be refused in the gateway's words, with nothing run; when there
  is none it is refused as today.
- **FR-013**: The agent's runtime MUST carry several turns at once
  without mixing them: each turn's calls name that turn's run, a turn
  is offered only the tools its own run names, and stopping one turn
  stops no other. An automated check MUST show this with the runtime's
  own code and several turns in progress together.
- **FR-014**: No new lock is put between an agent's runs for the
  changes they make: every change still asks the person or follows
  their standing rule, and a contact change still carries the mark of
  a fresh read.
- **FR-015**: An agent's session (its browser) MUST be used by one of
  its runs at a time. Another run's call that needs it waits as a call
  waits while the person is in control, is woken when the session is
  free, and past that wait is answered in the gateway's own words with
  nothing done. The person's control of a session still comes before
  any run's use of it.
- **FR-016**: The eval's own gateway MUST keep to one background run
  at a time, because its harness plays one run's runtime at a time.

**One gate**

- **FR-017**: Every result an agent receives from a call MUST pass one
  gate call, whichever way the call was made: a tool called directly,
  a script, a call a script makes, and a run's own call with no model.
  That one call takes the call's place in the sitting or finds calls
  closed, has the call made, notes what was read for the reply's
  links, labels and records what came back, and gives the gateway's
  lines.
- **FR-018**: What the one gate call does MUST be the same for every
  caller: a line the agent was already told is given once; whether a
  result was cut to its room is worked out one way; what a result read
  is noted for the reply's links; a refused call of the tool that
  takes long work is answered by one rule. What may differ is only what the caller is (a
  script is not a call of its own, a budgeted script's calls take no
  place, the tool that takes long work is never counted or closed), as
  today.
- **FR-019**: The gate's rules themselves (the labels, their order,
  the lines' words, the count of a sitting's calls, when calls close)
  MUST NOT change.

**Waiting**

- **FR-020**: A chat waiting for its agent MUST be woken when a run of
  that agent ends, once that end is stored.
- **FR-021**: Background model work that waits for chats to finish MUST
  be woken when a chat's run ends, and MUST NOT look again many times a
  second.
- **FR-022**: A chat's streamed reply MUST be sent a card when the card
  is delivered, by being woken; so MUST a waiting call that points its
  client at a new ask.
- **FR-023**: Each of these waits MAY keep a slow look, no more often
  than every two seconds, only as a guard against a missed wake-up.

**The scheduler**

- **FR-024**: The scheduler MUST have one pass: the one the gateway
  runs, which starts what is due and waits for none of it. The second
  pass, which waited for its runs, is removed.
- **FR-025**: Tests, and the test stack's route that hands a run to the
  eval's harness, MUST drive that one pass. A way to wait until what a
  pass started has ended and been posted MUST exist for them and MUST
  NOT change how the pass runs.
- **FR-026**: A run that breaks the gateway's own code MUST end failed
  as interrupted, with its source told and its result kept or dropped
  as the source says, and MUST leave every other run alone, its own
  agent's included. A test MUST show it.
- **FR-027**: What a restart does to runs in progress (each ends failed
  as interrupted, its source is told, none is run again) MUST be shown
  by a test that goes through the gateway's own start-up step.

**The record of the decision**

- **FR-028**: The decision that an agent has one background run at a
  time (ADR 0100) is amended by a new decision record, written within
  this spec's tasks, and the project's guide for contributors says
  where an agent's place in a run is decided and where a call's gate
  is.

### Key Entities

- **Run**: one request to an agent, from start to end, as stored: whose
  it is, what started it (a chat, a feature's source, an answer),
  which piece of work it is for, and how it ended. Unchanged.
- **An agent's places**: how many of an agent's runs may be in progress
  together: one chat and nothing beside it, or up to the limit of
  background runs. Nothing new is stored for it: it is read from the
  runs in progress.
- **A piece of work**: what a background run is for, named by the
  feature that started it and that feature's own id for it (a job, a
  schedule). At most one run of it is in progress.
- **The limit**: how many background runs one agent may have at once:
  one number for the install, set by the operator.
- **The gate's record of a call**: one row for each call of a run, as
  today.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With three different pieces of work due for one agent,
  all three are in progress at the same moment after one pass; with
  four, three are and the fourth starts within one pass of a place
  coming free.
- **SC-002**: A person's message to an agent with three background
  runs going is answered: each of the three has made way and the chat
  has started, with no wait added by the gateway beyond the time the
  runs take to stop.
- **SC-003**: While something waits (a chat for its agent, background
  model work for chats, a reply for a card), the gateway reads what is
  stored for that wait no more than once every two seconds, where
  today it reads it four to ten times a second.
- **SC-004**: The same call with the same result gets the same label,
  the same record and the same gateway lines by each of the four ways
  a call is made; the automated checks compare them.
- **SC-005**: There is one scheduler pass in the code, and every one of
  the callers of the removed pass (131 calls today: 130 in tests and
  the test stack's route) drives it.
- **SC-006**: A run that breaks, with two others of its agent in
  progress, ends alone: the two others finish as they would have.
- **SC-007**: Nothing in the gateway's memory says which runs an agent
  is in: after a restart with runs in progress, the first pass and the
  first chat behave as the stored runs say.
- **SC-008**: Several turns in progress together in one agent's
  runtime each make their calls in their own run, in an automated
  check.
- **SC-009**: Every check that passed before this change passes after
  it, with the limit at its default.

## Assumptions

- The turn module (specs/114) and the kernel and features groups
  (specs/112, specs/113) are in main; this builds on them.
- sesh has no household using it yet, and is built as if fresh: no
  setting, table or behaviour is kept for compatibility.
- A run that makes way, a run past its time limit and a chat's own
  wait keep the meaning specs/104 gave them. A sitting cut short by its
  limit still gets another sitting before it counts as a try.
- The limit is one number for the install, not one for each agent or
  each person: the owner asked for a limit with a default, and nothing
  yet needs a finer one.
- A run's time limit stays what it is. On one local model, runs that
  share it are each slower, as the owner was told when he chose 3.
- Background model work still waits whenever any chat is going, as
  today; only how it waits changes.
- Two other waits are already woken and keep the timers they have as
  their guard: a held call waiting for the person's answer, and a call
  waiting for the person to hand a session back. No finding named
  them.
- A pass still comes on the scheduler's own period; a place that comes
  free is filled at the next pass, as an agent's next run is today.
- Results are still posted oldest first, and the notices an agent is
  told are still told once, to whichever of its runs comes first.
- The crate move (its own spec) is built beside this one and moves the
  files this one changes; whichever is merged second takes the other's
  moves.
