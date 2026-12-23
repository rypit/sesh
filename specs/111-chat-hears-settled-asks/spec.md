# Feature Specification: A chat hears what came of its agent's earlier asks

**Feature Branch**: `claude/chat-hears-settled-asks-jsk8mp`

**Created**: 2026-12-23

**Status**: Draft

**Input**: The owner, 2026-12-23, after an architecture review of main
found that in a real chat the agent never hears that an earlier ask was
approved, declined or expired: "Start the fix". The fix he agreed to in
that review: when a chat starts, sesh takes what it has to tell the
agent and marks it as told, but the chat never passes it on, so it is
lost. A background run passes it on, and the eval does not go through
the real chat's path, so no test and no eval sees the gap. The chat
passes it on as a background run does, before the person's message,
with a test of the chat that fails today coming first, and nothing else
changes. The one module for a
whole turn, which the same review proposed, is a later spec.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - In a chat, the agent hears what came of what it asked for (Priority: P1)

An agent asks its owner for a yes before a change: to send a mail, say.
The chat's reply ends, and the ask waits on its card. Later the owner
declines it, or lets it lapse, or approves it and it is done, or it
could not be done. The next time the owner writes to the agent, the
agent is told what came of the ask, in the gateway's own fixed words,
before it reads the owner's message. So it does not ask again for what
was declined, does not say a mail is still waiting when it was sent, and
does not try again what may already have been done.

**Why this priority**: it is the whole fix. Today sesh marks these as
told when a chat starts and then drops them, so the agent never hears.
A declined change is asked for again; a change whose outcome is unknown
is not checked before it is tried again.

**Independent Test**: with the agent's runtime faked, let an agent's
ask be declined, then send a chat message as its owner through the chat
listener: what the runtime receives holds the gateway's line that the
owner declined it. On main today it holds no such line.

**Acceptance Scenarios**:

1. **Given** an ask of the agent's that its owner declined, **When**
   the owner next writes to the agent in a chat, **Then** what reaches
   the agent that turn says the owner declined that action and not to
   retry it, before anything the chat app sent.
2. **Given** an ask that expired unanswered, **When** the owner next
   writes, **Then** the agent is told it expired and that making the
   call again asks again.
3. **Given** an ask the owner approved, **When** the owner next writes
   and no run has told the agent since, **Then** the agent is told what
   came of it: done, could not be done, not known whether it was done,
   or still waiting on the owner to connect an account or confirm at
   the service.
4. **Given** several things to tell, **When** the chat starts, **Then**
   the agent is told all of them, oldest first, as a background run is.
5. **Given** the agent was told in one chat turn, **When** the owner
   writes again, **Then** it is not told a second time.

---

### User Story 2 - The rest of what sesh has to tell an agent reaches a chat too (Priority: P1)

What sesh has to tell an agent is one list: its settled asks, a change
of its own that a restart left with an unknown outcome, and a session
its owner took over and gave back. A chat's start takes the whole list
and marks it told, so all of it is lost today, not only the asks. With
the fix all of it reaches the chat, as it reaches a background run.

**Why this priority**: the same loss, of the same list, by the same
missing step. Leaving these out would take more work than passing them
on, and a restart's unknown change is the one sesh most needs the agent
to hear (constitution XI: the agent is told, and checks before trying
again).

**Independent Test**: with something of each kind waiting for an agent,
send a chat message as its owner: what the runtime receives holds each
line once.

**Acceptance Scenarios**:

1. **Given** a change of the agent's that a restart left unknown,
   **When** the owner next writes to the agent, **Then** the agent is
   told that whether it was done is unknown.
2. **Given** a session the owner took over and gave back, **When** the
   owner next writes, **Then** the agent is told to look again before
   it carries on.

---

### User Story 3 - A chat with nothing to be told is exactly as it is today (Priority: P2)

Most chat turns have nothing waiting for the agent. For those, what
reaches the agent's runtime is what reaches it today: no empty heading,
no new line, nothing moved. And a chat never hears what belongs to
another person's agent.

**Why this priority**: the fix must not cost every turn anything, on a
small local model above all, where every line of a prompt counts and an
unchanged opening lets the model's server keep its work from one turn
to the next.

**Independent Test**: send a chat message for an agent with nothing
waiting: what the runtime receives is the same as before the change.

**Acceptance Scenarios**:

1. **Given** nothing to tell the agent, **When** the owner writes,
   **Then** what reaches the runtime is what reaches it today.
2. **Given** something to tell one person's agent, **When** another
   person writes to their own agent, **Then** nothing of it reaches
   that chat, and it still waits for the agent it is for.
3. **Given** a chat that is refused before it starts (not the agent's
   owner, an answer to a card, the agent busy with a background run),
   **When** it is refused, **Then** nothing is taken or marked told.

---

### Edge Cases

- The owner answers an ask while the agent's chat turn is still in
  progress: the agent hears with its next tool result, as today. This
  spec changes nothing there.
- The owner approves an ask a chat's run ended waiting on, and writes
  in the chat before the follow-up run sesh queues has started: today
  the chat takes the news and drops it, and the follow-up run, whose
  words say "the notices say what came of it", starts with none. With
  the fix the chat's agent is told; the follow-up run then has only its
  record, as it has today in that order of events.
- The agent's runtime cannot be reached, or the request is refused,
  after the chat's run started: what was to be told is already marked
  told and is lost, as it is for a background run whose runtime fails.
  Not changed here (see Assumptions).
- The chat app sends the whole conversation each turn and never had the
  gateway's lines in it, so a later turn does not show them again. What
  stays in the conversation is what the agent said about them.
- The chat app, or a person through it, sends a message made to look
  like the gateway's lines: it arrives after the gateway's own, as any
  message of the chat app's does today. Nothing in this spec gives it
  more standing than it has now.
- A temporary chat (one the chat app does not store): told as any
  other chat is.
- Many things to tell at once (a week of expired asks, say): all are
  told, one line each, as a background run is told them. No limit is
  added here; each line is one short sentence.
- A chat whose reply comes whole and one whose reply is streamed: what
  reaches the agent is put together before the reply, so both are told
  alike.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a chat's run starts, everything the gateway has to
  tell that agent since it last heard (its settled asks, its changes a
  restart left unknown, its sessions given back) MUST be in what reaches
  the agent's runtime for that turn.
- **FR-002**: It MUST come with the gateway's own lines, after the ones
  a chat already gets, and before anything the chat app sent, the
  person's message included.
- **FR-003**: It MUST be headed and worded exactly as in a background
  run, from one definition that both use, so the two cannot drift.
- **FR-004**: Each thing MUST be told once: a later chat turn, or a
  later background run, is not told it again. (This is how it is taken
  today; the fix must not change it.)
- **FR-005**: With nothing to tell, what reaches the runtime MUST be
  byte for byte what reaches it today.
- **FR-006**: What is told MUST hold only the gateway's fixed words and
  the names of a feature and its action; nothing an agent, a person or
  an outside source wrote. (This is how the lines are made today; the
  fix must not add anything to them.)
- **FR-007**: Only the agent's own news reaches its chat; nothing of
  another owner's agent. A chat refused before its run starts takes
  nothing.
- **FR-008**: A test of the chat, through the chat listener with the
  agent's runtime faked, MUST come first and MUST fail on main as it is
  today for want of the gateway's line; it passes with the fix.
- **FR-009**: Nothing else changes: when and how the news is taken and
  marked told, a background run's request, the test stack's chat, the
  reply, the cards, and what the chat app is sent.
- **FR-010**: The relay's own description of what reaches the runtime
  MUST name the new lines, so the code's words stay true.

### Key Entities

- **Notice**: one thing the gateway has to tell an agent, in the
  gateway's fixed words: an ask settled (approved and done, approved
  and not done, approved with an unknown outcome, approved and waiting
  on the owner, declined, expired), a change a restart left unknown, or
  a session given back. Told to its agent once.
- **A chat's run**: the run a person's message to their agent starts;
  its request is what the gateway sends the agent's runtime for that
  turn.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After an ask is declined, expired or approved, the very
  next chat turn tells the agent, every time: the test of FR-008 fails
  before the change and passes after.
- **SC-002**: The words a chat's agent is told are the same, letter for
  letter, as a background run's for the same news.
- **SC-003**: A chat turn with nothing to tell sends the runtime exactly
  what it sends today.
- **SC-004**: Nothing is told twice and nothing reaches another
  person's agent, in every test.
- **SC-005**: `make check` passes, with the tests that exist today
  untouched except where they name what reaches the runtime.

## Assumptions

- "Before the person's message" is met by putting the lines with the
  gateway's other opening lines, which come before the whole of what
  the chat app sent. That is where a background run has them, and the
  agent's runtime already reads every such line as the gateway's.
- A chat tells the agent everything on the list, not only settled asks:
  the list is taken whole and marked told whole (User Story 2).
- News lost when a chat or a background run fails after it was taken is
  not fixed here. It is the same for both today, and where a turn is
  put together in one place (the later spec) is where to fix it once.
- The eval and the test stack's chat are not changed. The test stack's
  chat hands the news back to whoever started it, and the eval's
  harness does not pass it to the agent either; the eval walking the
  same path as a real chat is the later spec's, and fixes that there.
- No person sees anything new: no card, no text beside a card, no
  setting.
- sesh has no users yet and is built as if fresh: nothing is migrated
  and nothing told-and-lost before the fix is brought back.
