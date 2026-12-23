# Feature Specification: The kernel group: states, stored calls, contexts and audit each in one place

**Feature Branch**: `claude/kernel-group-lqiybb`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23, "Start the kernel group", after the
architecture review of main at 5334c8f (the `architecture-review`
skill, findings 2, 6 and 8) and his "Yes" to its seven questions:

1. An ask's state becomes a fixed set owned by the ask module, which
   also says where an ask stands now (expired included) and makes every
   change of state; the gate, the cards and the status code ask it
   instead of comparing strings.
2. Outside operations, a job's list rows and service confirmations get
   the same treatment in this spec.
3. An approved ask, a confirmed step and an approved list row all run
   through one kernel path that redoes the checks, writes the audit row
   and records the run.
4. One kernel method opens the person's transaction, gives the feature
   its context, commits or rolls back, and always wakes the background
   worker.
5. The audit module records both the attempt and its outcome in one
   call (not by routing the core's own steps through the kernel's
   action path).
6. When an audit row can't be written, a step that changes something is
   refused, while a read carries on. This is the one behaviour change.
7. Remove the unused `record_status`.

The owner's standing rule: "please remember to always use speckit".

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An ask stands the same wherever it is read (Priority: P1)

RJ's agent asks to send an email and RJ doesn't answer. The ask's time
runs out at 2:00, but the gateway's housekeeping, which marks it
expired, runs a minute later. In that minute five places read the ask:
the gate (when the agent makes the call again), the ask's card, the
status page, a job waiting on the ask, and the notice the agent gets.
Today each works out "is it still waiting?" for itself by comparing
words, and a sixth place added later would have to copy the rule again
and could get it wrong. With this change one place answers where an ask
stands now, and every reader asks it.

**Why this priority**: an ask is the person's yes or no. Two places
that disagree about whether it still waits is how a late yes could run
a call, or a card could offer buttons that do nothing.

**Independent Test**: store an ask whose time has passed and that the
housekeeping has not marked yet, and read it from each place: all say
expired, and none offers an answer.

**Acceptance Scenarios**:

1. **Given** an ask still marked as waiting whose time has passed,
   **When** the gate, the card, the status page, a job's wait and the
   answer read it, **Then** each treats it as expired.
2. **Given** an ask in each state it can be in (waiting, running, done
   with each outcome, declined, expired), **When** its card's state and
   its notice's words are asked for, **Then** both come from one
   mapping, and every state and outcome has an answer.
3. **Given** an ask that is done, declined or expired, **When** anything
   tries to move it to another state, **Then** nothing changes and the
   caller is told it did not move.
4. **Given** the code of the core, **When** it is searched outside the
   ask module and tests, **Then** no place compares an ask's state or
   outcome with a word, and no place writes an ask's state.
5. **Given** a stored ask whose state or outcome is a word outside the
   fixed sets, **When** it is read, **Then** the read fails as a
   database error rather than being taken for some other state.

---

### User Story 2 - Nothing of the core's changes without its audit row (Priority: P1)

The audit log's database is down for a minute. Today a change made
through the kernel's action path is refused, as it should be. But the
core's own steps outside that path (forgetting a grant the authority
took back, pruning the audit log, a person taking over a browser
session) go ahead, and the write that failed is thrown away: nobody
ever learns a row is missing. In all, 26 writes in 17 files discard
their failure. With this change a core step that changes something
writes its attempt first and is refused if that can't be written; its
outcome is written by the same call; and a row that only records
something that already happened or was refused is still written
best-effort, but a failure is said in the gateway's own log instead of
vanishing.

**Why this priority**: the audit log is how the operator learns what
sesh did. A change with no row, and no sign that a row is missing, is
the one thing it must not have. This is the group's one change of
behaviour.

**Independent Test**: take the audit log down, try each kind of core
step, and see that a changing step changed nothing and said why, and
that a refusal or a count still did its work and left a line in the
gateway's log.

**Acceptance Scenarios**:

1. **Given** the audit log can't be written, **When** a core step that
   changes something is tried (a setting saved, a secret rotated, a
   grant or a site login saved or forgotten, a grant found gone at its
   authority, a session taken over, the audit log pruned), **Then**
   nothing is changed and whoever tried it is told the audit log is
   unavailable.
2. **Given** the audit log can be written, **When** such a step runs,
   **Then** the log holds its attempt and its outcome, written by one
   call, the attempt before the change.
3. **Given** the attempt was written and the change made, **When** the
   outcome row can't be written, **Then** the step's own result stands
   and is told as it is, and the gateway's log says an audit row was
   lost, naming who, the feature, the action and the outcome, never any
   content.
4. **Given** the audit log can't be written, **When** the core refuses
   something or records what already happened (a failed login, a
   refused token, a lapsed answer, a relay refusal, a model call's row,
   the hosts a turn reached, a live view opened or handed back, the
   person's input counts), **Then** the refusal still stands or the
   work carries on, and the gateway's log says a row was lost.
5. **Given** the code of the core, **When** it is searched outside the
   audit module and tests, **Then** no place throws away the result of
   an audit write.
6. **Given** the audit log can't be written, **When** a read is made
   through the kernel's action path or a card is drawn, **Then** it is
   refused as it is today: this spec loosens nothing.

---

### User Story 3 - A stored call runs the same way whatever let it run (Priority: P2)

Three things run a call the agent made earlier: RJ's yes to an ask, his
answer to a service's own confirmation, and his yes to a job's list of
changes, row by row. Each rebuilds the call, checks the agent still
belongs to him, finds the action, checks the arguments, writes the
audit row and records it in the run. Today each does that in its own
copy, and the copies have drifted: a confirmed step does not run the
change's own check again, though what RJ said yes to may have changed
since. With this change one path does it for all three, and each caller
keeps only what is its own (its note in the audit log, and how it
settles).

**Why this priority**: these are the calls that run on a person's yes
with no model present. One path means a check added to one is added to
all.

**Independent Test**: for each of the three, remove the agent, change
its owner, withdraw its feature, break its arguments, and make its
change's check fail: each is refused the same way, with one audit row
that says it was approved and not run, and the run's record says
refused.

**Acceptance Scenarios**:

1. **Given** an approved ask, a confirmed step and an approved list
   row, **When** each runs, **Then** each passes the same checks in the
   same order: the agent exists, its owner is the stored call's owner,
   its feature is granted and the action offered to it, the arguments
   fit the action, and the change's own check passes.
2. **Given** any of those checks fails, **When** the stored call would
   run, **Then** it doesn't, one audit row says which approval it had
   and why it was not run, and its entry in the run that made the call,
   where it has one, says refused.
3. **Given** all checks pass, **When** it runs, **Then** its attempt and
   outcome rows carry the stored call's id and its caller's note
   ("approved …", "confirmed …", "approved … row n"), and the run's
   record gets its outcome as today.
4. **Given** a confirmed step whose change's own check now fails,
   **When** the person allows it at the service, **Then** it is not
   run (today it would be).

---

### User Story 4 - Work a feature leaves for later always starts promptly (Priority: P2)

A feature's code runs with a context: the person's transaction and the
handles it may use. Seventeen places in the core open one, each with
its own copy of "begin, build, run, commit or roll back, wake the
background worker if work was added". Nine of them drop the wake.
Today that costs nothing, because only `files` adds deferred work and
none of those nine runs it; but the first feature whose hook or job
source adds work would see it sit for up to 30 seconds. With this
change one method opens a context, and it always wakes the worker when
work was added and kept.

**Why this priority**: it is a trap, not a fault today; closing it is
cheap now and the turn module and the features group build on it.

**Independent Test**: from each kind of place that opens a context (an
action, a hook, a job source's call, a card, deferred work,
housekeeping), add deferred work and see the worker woken once the
work is committed, and not woken when the transaction is rolled back.

**Acceptance Scenarios**:

1. **Given** feature code that adds deferred work in a context that is
   committed, **When** it returns, **Then** the background worker is
   woken, wherever the context was opened.
2. **Given** a context opened only to read (always rolled back),
   **When** its code returns, **Then** nothing it did is kept and the
   worker is not woken.
3. **Given** feature code that asks another feature something inside
   its own transaction (a job asking what holds long work), **When**
   that other feature adds deferred work, **Then** the wake is not
   lost: it follows the transaction they share.
4. **Given** the code of the core, **When** it is searched outside the
   one method, the context's own module and tests, **Then** no place
   builds a feature's context itself.

---

### User Story 5 - Operations, list rows and confirmations get the same care (Priority: P3)

An outside operation (started, done, failed, unknown), a row of a job's
list (listed, made, skipped, failed, unticked, declined, expired) and a
service's confirmation (waiting, allowed, denied, expired, and how its
repeat ended) are each kept as words too, compared in the kernel and
the cards. With this change each has its fixed set, owned by its
module, which also answers where a confirmation stands now (a waiting
one past its time is expired) and makes every change of state.

**Why this priority**: the same fault as the ask's, with less riding on
it: fewer readers, and the database already refuses a word outside the
set.

**Independent Test**: for each of the three, read a stored row in every
state, and try a move its module does not allow.

**Acceptance Scenarios**:

1. **Given** a confirmation still marked as waiting whose time has
   passed, **When** its card and its answer read it, **Then** both
   treat it as expired.
2. **Given** a list's row, an operation or a confirmation, **When** the
   kernel or a card needs its state, **Then** it reads a value of the
   fixed set from the row's module and compares no words.
3. **Given** a list declined or expired, **When** its ask closes,
   **Then** the list module closes its rows; the ask module writes no
   list row itself.

---

### Edge Cases

- An ask is answered in the same moment it expires: one of the two
  wins, by the same compare-and-set as today, and the loser is told it
  was already answered or has expired.
- An ask's time has passed and the housekeeping has not run: the gate's
  next same call marks it expired and asks again, as today.
- A core step's attempt row is written and the gateway stops before the
  outcome row: the log holds an attempt with no outcome, which reads as
  "outcome unknown", as it does for a change through the action path.
- The audit log comes back while a step is being refused: the refusal
  stands; the person tries again.
- A hand-back whose row can't be written: the session is handed back
  all the same. Refusing it would leave the person holding a session
  they tried to give up.
- A stored call whose run is gone (pruned): it still runs, as today,
  with its audit rows and no entry in a run.
- A list row whose "before" can no longer be read: skipped, as today.
- Feature code that panics or is cancelled inside a context: its
  transaction is rolled back and the worker is not woken.

## Clarifications

### Session 2026-12-23

The owner answered the review's seven questions before this spec was
written (Input). These five were left open by those answers. They were
asked and answered in his absence, from his answers, the constitution
and the code on main; each is listed again under "Choices for the
owner" in the pull request, and he can overturn any.

- Q: Does "a read carries on" also loosen the two reads that are
  refused today when the audit log is down (a read through the kernel's
  action path, and a card being drawn)? → A: No. Answer 6 is about the
  writes whose failure is thrown away today. Those two reads already
  handle the failure, by refusing; loosening them would weaken a check
  (principle X) nobody asked to weaken (US2 scenario 6).
- Q: When a core step's attempt was written, the change was made, and
  the outcome row can't be written, what is the caller told? → A: The
  step's own result, as it is; the gateway's log says the row was lost.
  The attempt row is already in the log, and an attempt with no outcome
  reads as "outcome unknown" there. Telling the person "it failed" when
  it was made would be the worse lie (FR-017).
- Q: Is handing a session back a change to refuse when its row can't be
  written? → A: No. It is recorded as what happened. Refusing it would
  leave the person holding a session they gave up, or one whose time
  ran out. Taking a session over is a change and is refused (FR-019).
- Q: Does a confirmed step get the change's own check again, which it
  doesn't today? → A: Yes. Answer 3 is one path that redoes the checks;
  what the person said yes to may have changed since, for a
  confirmation as for an ask (US3 scenario 4).
- Q: A list's row has no entry of its own in the run; what does "the
  run's record says refused" mean for it? → A: Nothing for the row. The
  list's one entry is settled from the tally, where a row not run
  counts as failed, as today (FR-009, FR-010).
- Q: Must a takeover write an attempt row and an outcome row? → A: No.
  It is made in memory and can't fail once begun, so two rows would say
  one thing. Its one row, as today, is written first, and the session
  is not taken over without it (FR-019).
- Q: What changes for an outside operation, whose module already ends
  it with a fixed set and whose state nothing else reads? → A: Nothing
  in its code. It is one of the four modules the check of FR-023 holds
  a state's words to.
- Q: Do the tables change (a state's column type, its words)? → A: No.
  Each table already refuses a word outside its set, and the audit
  log's words are a kept interface. The fixed sets live in the code
  (FR-001, FR-005).

## Requirements *(mandatory)*

### Functional Requirements

**Asks**

- **FR-001**: An ask's state MUST be one of a fixed set (waiting,
  running, done, declined, expired) and its stored call's outcome one
  of a fixed set (done, refused, failed, unknown, waiting on the
  person), each kept under the words the tables hold today. A stored
  word outside its set MUST fail the read.
- **FR-002**: The ask module MUST answer where an ask stands at a given
  time: waiting, expired (whether or not it is marked so yet), running,
  declined, or ended with its outcome; and whether its outcome can
  still be collected. The gate, the ask's card and its press, the
  status page, a job's wait, the answer path, the chat's courtesy
  notice and a run's cancel MUST use that answer.
- **FR-003**: The ask module MUST map where an ask stands to what the
  card shows and to what the agent's notice says, once; every state and
  outcome MUST have both.
- **FR-004**: Every change of an ask's state MUST be made by the ask
  module, only along waiting → running, waiting → declined, waiting →
  expired and running → done, as a compare-and-set that reports whether
  it moved. No other module may write an ask's state or select asks by
  a state's word.

**Operations, list rows, confirmations**

- **FR-005**: An outside operation's state, a list row's state and a
  confirmation's status and outcome MUST each be a fixed set owned by
  its module, kept under today's words; wherever a row's state is read
  into the gateway, a stored word outside its set MUST fail the read.
- **FR-006**: The confirmation module MUST answer where a confirmation
  stands at a given time (waiting, expired whether or not marked,
  allowed, denied) and make every change of its status and outcome.
  The confirmation card, its press and the answer MUST use it.
- **FR-007**: The list module MUST make every change of a list row's
  state, including closing a declined, expired or cut-off list's rows;
  the ask module MUST NOT write list rows.

**Stored calls**

- **FR-008**: One kernel path MUST run a stored call for an approved
  ask, a confirmed step and an approved list row. It MUST, in order:
  rebuild the call as the agent that made it; derive the owner and
  refuse if it is not the stored call's owner; find the action as that
  agent may call it; check the arguments; run the change's own check;
  then run it with its attempt and outcome audit rows under the stored
  call's id, and record it in the run that made the call.
- **FR-009**: When a check of FR-008 fails, the call MUST NOT run, one
  audit row MUST say which approval it had and why it was not run, and
  the call's entry in the run, where it has one, MUST say refused.
- **FR-010**: A caller of that path MUST supply only what differs: the
  stored call (agent, run, feature, action, arguments, id), its note,
  what the person chose or confirmed, and which entry of the run it
  settles (the ask's own, a new one, or none for a list's row).
- **FR-011**: What each of the three reports afterwards (an ask's
  outcome and what it waits on, a confirmation's outcome, a list's
  tally) MUST stay as it is today, except FR-008's check now made for a
  confirmed step.

**Contexts**

- **FR-012**: One kernel method MUST open a feature's context: the
  transaction bound to the owner, the context for the feature and
  actor (and run, where there is one), and its ending: committed when
  the code succeeded and the caller wants it kept, rolled back
  otherwise.
- **FR-013**: After a commit, that method MUST wake the deferred worker
  if the code added deferred work; after a rollback it MUST NOT.
- **FR-014**: A context made for another feature inside an open
  transaction MUST share that transaction's record of work added, so
  FR-013 holds for it.
- **FR-015**: No code outside that method, the context's own module and
  tests may construct a feature's context.

**Audit**

- **FR-016**: The audit module MUST offer one call for a core step that
  changes something: it writes the attempt, runs the step only if the
  attempt was written, and writes the outcome the step came to. If the
  attempt can't be written the step MUST NOT run and the caller MUST be
  told the audit log is unavailable.
- **FR-017**: If the outcome row can't be written, the step's result
  MUST be returned as it is, and the gateway's log MUST say an audit
  row was lost, with the actor's kind, the feature, the action and the
  outcome, and nothing else.
- **FR-018**: The audit module MUST offer one call for a row that
  records a refusal or something that already happened; it never stops
  the work, and a failure is said in the gateway's log as in FR-017.
- **FR-019**: Every core step outside the kernel's action path that
  changes something MUST use FR-016's call: saving notification
  settings, rotating a secret, saving or forgetting a grant or a
  client, forgetting a grant gone at its authority, saving or
  forgetting a site login, and pruning the audit log. A step that
  can't fail once begun (taking over a session) MUST write its one row
  first and MUST NOT happen without it.
- **FR-020**: Every other audit write of the core outside the action
  path MUST use FR-016's or FR-018's call or handle the write's failure
  itself; none may discard it.
- **FR-021**: What the audit log holds for a step that succeeds MUST
  stay as it is today (the same rows, outcomes and reasons), except
  where a step gains the attempt row FR-019 requires.

**Housekeeping**

- **FR-022**: The unused `record_status` of a feature's context MUST be
  removed.
- **FR-023**: Checks that run in `make check` MUST hold FR-004 (no
  state word compared or written outside its module), FR-015 (no
  context built outside the one method) and FR-020 (no audit write
  discarded), so that a later change can't quietly bring any back.

### Key Entities

- **Ask**: an agent's change waiting on its person; a state, a stored
  call, and, once run, an outcome delivered to the agent once.
- **Operation record**: that a change reaching outside sesh was under
  way, and how it ended.
- **List row**: one change a job's step listed, and where it ended.
- **Confirmation**: a service's own question to the person about one
  tool call, its answer, and how the repeat ended.
- **Stored call**: a call an agent made that runs later on the person's
  yes: an ask's, a confirmation's or a list row's.
- **Context**: what feature code is handed: the owner's transaction and
  the handles its declaration allows.
- **Audit row**: who did what to which feature and action, with what
  outcome, never content.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An ask past its time reads as expired in every place
  FR-002 names that asks whether it still waits, proven by one test
  that reads it from each.
- **SC-002**: Outside each state's own module and tests, the core
  compares or writes a state's word in 0 places (17 for "pending"
  alone today).
- **SC-003**: The three stored-call callers share one path: each
  refusal case of FR-008 has one test that runs it for all three and
  sees the same refusal, audit row and run record.
- **SC-004**: A feature's context is built in 1 place outside its own
  module and tests (19 today), and deferred work added from any of
  them wakes the worker as its commit returns (it waits up to 30
  seconds from 9 of them today).
- **SC-005**: With the audit log down, 0 core steps that change
  something go ahead (at least 3 do today), and 0 audit writes are
  discarded without a line in the gateway's log (26 today).
- **SC-006**: With the audit log up, every existing test of the
  kernel, the conformance walk, the cards and the stack passes
  unchanged except where it asserted a behaviour this spec changes;
  each such test is named in the pull request.

## Assumptions

- "A read carries on" (answer 6) covers the core's own rows whose
  failure is discarded today: refusals, counts and records of what
  already happened. The two reads that already refuse when the audit
  log is down (a read through the kernel's action path, a card being
  drawn) keep refusing: loosening them would weaken a check the
  constitution's principle X protects, and the owner did not ask for
  that.
- A step that gives something back or ends it (a session handed back,
  by the person or by its time running out) is a record of what
  happened, not a change to refuse.
- Pruning the audit log writes its attempt row each time it runs, not
  only when rows were deleted, since the attempt comes before it knows
  whether any are old enough.
- The tables keep their columns and words: sesh is built as if fresh,
  but nothing here needs a table to change, and the eval and the
  operator's tools read the audit log's words.
- A run's own states and the outcome words of a run's entries belong to
  the runs group, and the three ways a turn is put together to the turn
  module; neither is part of this spec. The fix that lets a chat hear
  its settled asks is being built separately and only reads what the
  ask module hands over.
- The gateway's own log (its standard output, as the operator sees with
  the container's logs) is where a lost audit row is said. No alert or
  doctor check is added.
