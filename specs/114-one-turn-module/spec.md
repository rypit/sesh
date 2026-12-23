# Feature Specification: One turn module for a chat, a background run and the eval

**Feature Branch**: `claude/turn-module-9wm7kk`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23: "Start the turn module", after an
architecture review of main found that a turn (one request to an agent,
from what it is told first to the end of its run) is put together three
ways: by the chat listener, by the scheduler for a background run, and
by the test stack's chat route the eval uses. The three have drifted:
a real chat never told its agent what came of its earlier asks (fixed
alone, specs/111), and the eval never saw it because the eval does not
go the way a real chat goes. He settled the shape in that review, by
"Yes" to each of its questions: one module beside where a run starts
and ends owns a whole turn (what the agent is told first, the request
to the agent's runtime, cleaning the reply, checking its links, the
steps after the turn, and the run's end); a chat, a background run and
the eval's chat all go through it; the turn always gives back the reply
as a stream of checked pieces, which a chat streams and anyone else
reads to the end, so links are checked one way; every ending forgets
what the run read, a cancelled run's and a recovered one's too; the
chat listener keeps only what is the chat app's, with its card refresh
left as it is, and the scheduler only what is a background run's; the
turn is tested directly with a fake runtime, the chat listener's tests
keep only the chat app's parts, and tests of the hand-built ways go.

## Clarifications

### Session 2026-12-23

Asked and answered in the owner's absence, from his answers in the
review (eight questions, each "Yes"), the code on main and specs/111.
None changes what he settled; each is a choice his answers leave open,
listed again under "Choices for the owner" in the pull request, and he
can overturn any.

- Q: When a chat's runtime can't be reached or refuses, do the steps
  after a turn still run, as they do today for a background run whose
  runtime fails, or not, as for a chat today? → A: They run. The two
  differ today only because each way was built by hand; with one turn
  there is one rule: once a turn's opening lines were put together, its
  after-steps run once before its run ends, whether or not the runtime
  answered. For a chat that failed they have nothing to show (no call
  was made), and the hosts the agent reached are still written to that
  turn's audit row and not the next one's.
- Q: Is what a runtime's reply had dropped from it in a background run
  audited, as a chat's is? → A: Yes: the same row (the kind and how
  many, never content), with the run it belongs to. Today a background
  run's is dropped without a row.
- Q: When a turn fails after its news was taken (the runtime down), is
  the news put back for the next turn? → A: No, left as today for both
  kinds of turn. It changes when a thing counts as told, which the
  owner was not asked; it is now one change in one place, for a later
  spec.
- Q: The eval tells each chat one fixed time, so its task about the day
  of the week has one right answer; with the gateway now writing the
  line with the time, who says the fixed time? → A: The harness, which
  already plays the runtime and already moves that line into the
  person's message: it says its fixed time in place of that one line,
  and uses everything else it is handed as it is. The test stack's
  route gets no parameter for the time.
- Q: Is what a runtime sends after its reply's end marker still passed
  on to a chat, as today? → A: No. The reply is over at its end marker;
  nothing after it is read, for any kind of turn.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The eval goes the way a real chat goes (Priority: P1)

The owner runs `sesh eval` to learn how a model does on his own
install. Each task's chat is put together by the same part of the
gateway that puts a real chat together: the agent in the eval is told
who it is and whose it is, the time, the notes the features gathered
for the turn, and what came of its earlier asks, in the gateway's own
words and order; the model's reply is cleaned and its links are checked
as a real chat's are; the steps after a turn run; the run ends. The
harness still plays the chat app and the agent's runtime, and still
calls the model itself: it is handed what the runtime would have been
sent, and gives back what the runtime would have replied.

**Why this priority**: it is why the lost notices went unseen. The eval
is the owner's measure of whether sesh works with his model; a measure
that walks its own path measures that path. With one way to put a turn
together, a gap in a real chat is a gap in the eval, and a test.

**Independent Test**: on a test stack, with something waiting to be
told to the eval's agent, start a chat on the admin port: what the
harness is handed holds the gateway's notices and every other line a
real chat's runtime is sent, in the same order; give a reply with an
address the turn never saw, and what comes back has that address
replaced as a real chat's reply would.

**Acceptance Scenarios**:

1. **Given** an ask of the eval agent's that was declined, **When**
   the harness starts the next chat, **Then** what it is handed for the
   model holds the gateway's line that the owner declined it, where a
   real chat has it.
2. **Given** any chat the harness starts, **When** it is handed the
   turn, **Then** the gateway's lines in it (who the agent is, the
   time, the features' notes, the notices) are the ones a real chat's
   runtime is sent for the same agent and message, put together by the
   same code.
3. **Given** the harness gives the model's reply, **When** the chat
   ends, **Then** the reply was cleaned and checked as a real chat's,
   the steps after a turn ran, the run ended as a real chat's does, and
   the harness is told how it ended, what the turn showed the person
   and the reply as the person would read it.
4. **Given** a household's gateway (not a test stack), **When**
   anyone asks for the test chat, **Then** it is not there, as today.

---

### User Story 2 - A chat and a background run cannot drift apart again (Priority: P1)

Whatever starts a turn (the person's message in a chat, a schedule, a
job's sitting, the person's yes to an ask), one part of the gateway
puts it together and sees it through. What every agent is told first
is the same lines in the same order: who it is, the time, the
features' notes for the turn, the notices. What differs is only what
has to: a chat carries what the chat app sent; a background run carries
its source's fixed words, the stored request and what was done so far.
A line added for one kind of turn is there for every kind, because
there is one place to add it.

**Why this priority**: it is the finding. Three hand-built ways are
three chances to forget a step, and one was forgotten for weeks.

**Independent Test**: with a fake runtime, run a chat's turn and a
background run's turn for the same agent with the same news waiting:
both requests open with the same gateway lines in the same order, and
each thing is told once, to whichever came first.

**Acceptance Scenarios**:

1. **Given** the same agent and the same waiting news, **When** a chat
   turn or a background turn starts, **Then** its request opens with
   the same gateway lines, in the same order, worded alike.
2. **Given** a chat turn, **When** the request reaches the runtime,
   **Then** it holds what it holds today: the gateway's lines first,
   then what the chat app sent without its tools, files, cards and
   card answers.
3. **Given** a background turn, **When** the request reaches the
   runtime, **Then** it holds what it holds today: the gateway's lines,
   the source's fixed words, then the stored request with what was done
   so far after it, and only the tools its source names.
4. **Given** either kind of turn, **When** the reply ends or the
   runtime fails, **Then** the steps after a turn run once, before the
   run ends.

---

### User Story 3 - A reply's links are checked one way (Priority: P1)

A link in an agent's reply opens only if sesh saw its address that
turn; any other leads to the gateway's page for it (ADR 0086). Today a
streamed chat reply is checked by one piece of code and a whole reply
or a background run's result by another. With one turn, every reply
comes back from it as checked pieces: a chat passes them on as they
come, and a reply nobody is watching (a chat the chat app asked for
whole, a background run's result, the eval's) is read to its end and
kept. The same address is treated the same wherever the reply goes.

**Why this priority**: the link check is a safety rule of the product
(AGENTS.md: "A reply's links pass ... on every way to the chat"). Two
checks that must agree will one day not.

**Independent Test**: with a fake runtime that reads one address and
replies with that address, one it never read and one the person wrote,
take the reply three ways (streamed chat, whole chat, background run):
the three texts treat each address alike.

**Acceptance Scenarios**:

1. **Given** a reply naming an address the turn read, one the person
   wrote in the chat and one neither, **When** it is streamed to a
   chat, **Then** the first two pass and the third leads to its page,
   as today.
2. **Given** the same reply, **When** the chat app asked for it whole,
   **Then** the text is the same as the streamed one, joined.
3. **Given** the same reply from a background run, **When** its result
   is posted, **Then** its addresses were treated by the same rules.
4. **Given** an address split across pieces of a streamed reply,
   **When** it is checked, **Then** nothing of it goes out before it
   is whole and judged, as today.

---

### User Story 4 - Every ending forgets what the run read (Priority: P2)

While a run goes, the gateway keeps the addresses it read, so its
reply's links can be judged. When the run ends they are forgotten.
Today that happens when a chat ends, when a background run finishes or
makes way, and nowhere else: a cancelled run and a run ended because
the gateway's own code broke under it keep theirs until newer runs
push them out. With one ending for every run, whatever the ending, what
the run read goes with it.

**Why this priority**: it is a leak with a bound, not a breach: what
is kept is addresses, in memory, a fixed number of runs. But "forgotten
when the run ends" is what the link rule says, and it should be true of
every ending.

**Independent Test**: for each way a run can end (finished, waiting on
an ask, failed, past its time, made way for a chat, cancelled, cut off
and recovered), let the run read an address, end it that way, and ask
whether the address still counts as read for that run: it does not.

**Acceptance Scenarios**:

1. **Given** a run that read an address, **When** it is cancelled,
   **Then** the address no longer counts as read for it.
2. **Given** a background run that read an address, **When** it is
   ended as cut off (the gateway's code broke under it, or a restart),
   **Then** the address no longer counts as read for it.
3. **Given** any other ending, **When** the run has ended, **Then**
   the same holds, as it does today for most.

---

### User Story 5 - The person sees what they see today (Priority: P2)

Nothing about a chat or a background run changes for the person. A
chat's reply streams as it comes, plain, with its cards so far, the
cards of the steps after the turn before the reply's end, and the
files handed over after it. An answer to an ask's card is still the
gateway's own business and never reaches the agent. Only the agent's
owner may chat. A chat still waits for, and asks to make way, its
agent's background run. A background run is still cut at its time
limit, still makes way for a chat, still turns a job's list into one
ask, still ends from its record, and its result is still posted with
the gateway's status line first.

**Why this priority**: this change moves where things are done, not
what is done. Anything the person would notice is a fault in it.

**Independent Test**: the chat listener's and the scheduler's existing
behaviour tests pass, changed only where they named the hand-built
way; the stack's and the eval's own checks pass.

**Acceptance Scenarios**:

1. **Given** a chat, **When** its reply streams, **Then** the person
   gets the plain text, the cards and the files in the order they get
   them today.
2. **Given** the agent's runtime can't be reached or refuses, **When**
   a chat is sent, **Then** the run ends failed and the person is told
   only that, as today; the steps after a turn have run.
3. **Given** a background run past its time limit, or asked to make
   way, **When** it stops, **Then** it ends as it does today (cut
   short; made way, or waiting on what it asked), and the steps after
   a turn still run.
4. **Given** the person leaves a chat while its reply streams,
   **When** the chat listener notices, **Then** the run is ended and
   nothing is left in progress, as today.

---

### User Story 6 - A turn is tested as a turn (Priority: P3)

Whoever changes how a turn works (the owner's coding sessions) tests
it where it is: the turn, with a fake runtime that plays a script,
with no chat app, no signed header and no scheduler pass around it.
The chat listener's tests then cover what is the chat app's: who may
chat, the model list, answers to cards, card frames, the files event,
what is taken out of the chat app's request. The scheduler's cover
what is a background run's. Tests that only proved a hand-built way
are gone with it.

**Why this priority**: it is what keeps the first five true after the
next change. It comes last because it is for the people working on
sesh, not for the person using it.

**Independent Test**: the turn's own tests run with the test database
and no HTTP listener for the chat app; removing the turn's step that
adds the notices fails a turn test, not only a chat listener test.

**Acceptance Scenarios**:

1. **Given** the turn's tests, **When** they run, **Then** they cover
   what the agent is told first, the reply cleaned and checked, the
   steps after the turn and every ending, for a chat's turn and a
   background run's.
2. **Given** the chat listener's tests, **When** they run, **Then**
   none of them is the only test of something the turn does.
3. **Given** the repository's own checks, **When** a second place
   puts a turn together, asks an agent's runtime for a turn or ends a
   run, **Then** a check fails.

---

### Edge Cases

- The agent's runtime can't be reached, or answers with an error,
  after the run started: the steps after a turn run (they have nothing
  to show), the run ends failed and nothing is streamed; a chat's
  person is told only the runtime's own message, cut down, as today. What the agent was to be told is already marked told and is
  lost, as today for both kinds of turn; not changed here (see
  Assumptions).
- A reply with one piece too long, or too long in all: nothing more is
  read, the run has failed, and it is audited, as a chat's is today. A
  background run's reply longer than what is kept fails the run, as
  today.
- A reply that ends without its end marker: what was held back is
  checked and sent, the steps after the turn run, the run ends.
- Anything a runtime sends after its reply's end marker is not read.
- The chat app asked for the reply whole: the person gets one whole
  reply, with no cards on it, as today.
- The chat listener itself stops mid-reply (its task is dropped): the
  run ends failed, never left in progress, as today.
- A background run's reply holds the model's own thinking as well as
  its answer: only the answer is kept, as today, and only the answer's
  links make pages.
- The eval's setup chats, where the harness makes one tool call itself
  and no model is asked: they are turns too, with an empty reply.
- The eval tells every chat the same fixed time, so that its task
  about the day of the week has one right answer: the harness goes on
  saying that time in place of the gateway's own line with the time,
  and changes nothing else it is handed.
- A turn's request is for an agent that is gone, or whose owner is:
  the run ends failed and the runtime is not asked, as today.
- Two chats of one agent at once, a chat beside a background run: as
  today (one chat at a time; a chat waits and asks the run to make
  way). How an agent's runs take turns is the later runs group's.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: One part of the gateway, beside where a run starts and
  ends, MUST own a whole turn: what the agent is told first, the
  request to the agent's runtime, cleaning the reply, checking its
  links, the steps after the turn, and the run's end.
- **FR-002**: A chat's turn, a background run's turn and the test
  stack's chat MUST all go through it. No other part of the gateway
  puts a turn's opening lines together, asks an agent's runtime for a
  turn, cleans or checks a reply, or runs the steps before and after a
  turn.
- **FR-003**: What every turn's agent is told first MUST be the same
  gateway lines in the same order (who it is, the time, the features'
  notes for the turn, the notices), each from the one definition it
  has today; a chat's and a background run's requests MUST otherwise
  hold what they hold today.
- **FR-004**: The notices MUST be taken, and marked told, where the
  turn is put together, for every kind of turn: once each, to the
  agent they are for. A chat refused before its run starts takes
  nothing.
- **FR-005**: The agent's runtime MUST be asked for a turn in one way,
  which gives back the reply already cleaned by the rules a chat's
  reply is cleaned by today; nothing outside it reads a runtime's raw
  reply.
- **FR-006**: The turn MUST give back every reply as a stream of
  pieces whose links are already checked. A chat passes the pieces on
  as they come; a reply nobody watches is read to its end and its text
  kept. No second way to check a reply's links remains.
- **FR-007**: What is dropped from a reply MUST be audited by kind and
  count, never by content, for every turn; a reply cut for its length
  MUST be audited and its run failed.
- **FR-008**: The steps after a turn MUST run once for every turn
  whose opening lines were put together, before the run ends, whether
  or not the runtime answered and whatever stopped the reply (its end,
  an error, its time limit, making way, the person leaving).
- **FR-009**: Every run MUST end in one place, whatever the ending
  (finished, waiting, failed, past its time, made way, cancelled, cut
  off and recovered), and what the run read MUST be forgotten there.
- **FR-010**: A turn that is dropped before it ends (the code using it
  stopped) MUST still end its run, as failed: a chat's by the turn
  itself; a background run's by the scheduler's recovery of runs cut
  off, as today, so that its source is told.
- **FR-011**: The chat listener MUST keep only what is the chat
  app's: who may chat, the model list, answers to cards, what is taken
  out of the chat app's request, card frames and their refresh (left
  as it is), the files event, and the shape of what the chat app is
  sent.
- **FR-012**: The scheduler MUST keep only what is a background run's:
  what is due, its time limit, making way for a chat, a job's list,
  how it ended from its record, telling its source and posting its
  result.
- **FR-013**: The test stack's chat MUST run a whole turn through the
  same part: it hands the harness what the runtime would be sent, takes
  the reply the harness gives, and answers how the run ended, what the
  turn showed the person and the reply as checked. It stays a test
  stack's only, behind the admin token, audited as the operator's.
- **FR-014**: The eval's harness MUST use what it is handed for its
  chats (the gateway's lines, as it does for a background run's
  sittings), in place of lines it builds itself; the one line it
  replaces is the time (see Edge Cases).
- **FR-015**: For the person, a chat and a background run MUST behave
  as today (User Story 5); what an agent's runtime is sent MUST be what
  it is sent today for the same turn.
- **FR-016**: The turn MUST be tested directly with a fake runtime:
  the opening lines for both kinds of turn, the reply cleaned and
  checked (streamed, and read to the end), the steps after the turn,
  every ending, and a dropped turn. Tests of the chat listener cover
  the chat app's parts; tests that only covered a hand-built way are
  removed.
- **FR-017**: The repository's own checks MUST fail when a second
  place ends a run, forgets what a run read, puts a turn's opening
  lines together, or asks an agent's runtime for a turn.
- **FR-018**: The documents that say how a turn is put together (the
  agent instructions' map, the architecture document where it names
  these parts) MUST say what is true after the change.

### Key Entities

- **Turn**: one request to an agent, from what it is told first to the
  end of its run. Started by a person's message, a schedule, a job's
  sitting or an answer.
- **Opening lines**: what the gateway tells the agent before anything
  else in a turn: who it is, the time, the features' notes, the
  notices.
- **Checked piece**: a part of an agent's reply, cleaned, with every
  address in it judged against what the turn saw.
- **Ending**: how a run ended, one of a closed set; where what the run
  read is forgotten.
- **Agent's runtime**: the untrusted program that runs the model for
  an agent; asked for a turn in one way. In the eval the harness plays
  it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A turn is put together in one place: the repository's
  own checks find one, and fail on a second.
- **SC-002**: With news waiting for the eval's agent, the eval's next
  chat tells the model that news; before this change it did not.
- **SC-003**: For the same agent, message and waiting news, what the
  harness is handed on a test stack and what a real chat's runtime is
  sent open with the same gateway lines, letter for letter.
- **SC-004**: The same reply taken three ways (streamed, whole, a
  background run's result) treats every address alike, in a test.
- **SC-005**: After each of the seven endings, nothing the run read
  is kept, in a test each.
- **SC-006**: `make check` passes; every stack group and the eval's
  stack groups pass in CI; no test of the chat listener or the
  scheduler changed what it expects the person or the runtime to get.
- **SC-007**: The chat listener and the scheduler are each smaller
  than before: what they no longer do is counted in lines, in the pull
  request.

## Assumptions

- "Beside where a run starts and ends" is the runs part of the core.
  Starting a run stays where it is (a chat's by the chat listener's
  call, a background run's by the scheduler); how an agent's runs take
  turns, the chat's wait, the scheduler's loop and the card refresh's
  timing are the later runs group's and are not changed.
- A background run's end is still decided by the scheduler from its
  record (its rules are a background run's own); it is carried out by
  the one ending.
- What is dropped from a background run's reply is audited as a chat's
  is. Today it is dropped without a row. This is the one new audit
  row; it holds a kind and a count, never content.
- The runtime is asked as today: a chat with what the chat app sent
  and the key the chat app passed on, a background run with the
  runtime's own key and a streamed reply. The gateway does not start
  asking for a streamed reply where the chat app asked for a whole one.
- News lost when a turn fails after it was taken (the runtime down) is
  not fixed here: it is how both kinds of turn behave today, and the
  owner has not been asked. With one place where it is taken, it is
  now one change, for a later spec.
- The eval's harness still calls the model and the gateway's tools
  itself; it does not run the agent's real runtime. What the runtime
  itself adds (its own instructions about tools, moving the time and
  the notes into the person's message) the harness goes on doing as
  it does today for a background run's sittings.
- The eval's scoring still reads the model's own answer, as today;
  the reply as checked comes back from the test stack's chat for
  whoever wants it, and no task's expected answer changes.
- Job and schedule by name inside the runs part of the core are the
  features group's (another change, in progress); this change does not
  add to them and leaves them where they are.
- Ask states, the audit module and how a feature's context is opened
  are the kernel group's (another change, in progress) and are not
  touched beyond calling them as today.
- sesh has no users yet and is built as if fresh: no compatibility
  with the old test routes' shapes is kept; the eval's harness and the
  gateway change together.
