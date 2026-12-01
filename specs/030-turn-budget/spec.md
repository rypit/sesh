# Feature Specification: An agent's turn fits its model

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "Don't the main agentic models also need context configuration?" and, on the runtime keeping a turn within its chat model's limit, "Build it before files".

**Numbering**: `main` holds up to `specs/029` and ADR 0035 (checked 2026-12-01). This feature is `specs/030`. It changes no schema and no boundary, so it has no ADR of its own; ADR 0035 already records where context limits come from. Files in and out stays `specs/028` (ADR 0036, schema step 8) and is built after it.

## Context

Since specs/029 the operator says how many tokens each model takes, and
the gateway keeps its own calls within that. The agent's turns are
where a chat model's window actually fills, and nothing bounds them:

- **What goes in:** the instructions (the gateway's identity block and
  the person's own system text), the profile and recalled facts, the
  tools' descriptions, the conversation so far, and, step by step, every
  tool result of the turn.
- **What bounds it today:** the conversation is cut to 40 messages and
  24,000 characters, whatever the model. A tool result may be 64 KiB,
  about 21,000 tokens. On a model with a small window one result ends
  the turn with the model's own error; on a large one the fixed cut
  wastes most of the window.

So each agent runtime is told its model's limit and keeps a turn within
it.

## User Scenarios & Testing *(mandatory)*

The people involved are each household user chatting with their agent,
and the admin who named the model and its limit.

### User Story 1 - A long chat keeps working (Priority: P1)

A person has chatted with their agent for months in one chat. Each
reply still comes: the agent is sent the newest part of the chat that
fits its model, and always the latest message.

**Why this priority**: it is the commonest way a window fills.

**Independent Test**: with a limit of 4,096 tokens, a conversation of
200 long messages is answered; the model is sent the newest messages,
the latest among them, and its request is within the limit by the
runtime's estimate.

**Acceptance Scenarios**:

1. **Given** a conversation larger than the model takes, **When** a
   turn runs, **Then** the newest messages that fit are sent, the
   latest message is among them, and a cut conversation starts at a
   person's message.
2. **Given** a model with a large window, **When** a turn runs,
   **Then** more of the conversation is sent than the old fixed cut
   allowed, up to a ceiling.
3. **Given** no limit known (an install from before, or a test),
   **When** a turn runs, **Then** it is as before: 40 messages and
   24,000 characters.

### User Story 2 - A large tool result doesn't end the turn (Priority: P1)

The agent searches or reads something long. The result is cut to what
is left of the window, and the agent is told it was cut, so it can say
so or ask for less.

**Why this priority**: one 64 KiB result is larger than many local
models' whole window.

**Independent Test**: with a limit of 4,096 tokens, a tool that returns
60,000 characters gives the model a result cut to its room, ending in a
line that says it was cut; a second large result gets less; when no
room is left the result is a short note, and the turn still ends with
an answer.

**Acceptance Scenarios**:

1. **Given** a tool result larger than its room, **When** it is handed
   to the model, **Then** it is cut at a character boundary and ends
   with a line saying it was cut to fit the model.
2. **Given** several results in one turn, **When** each arrives,
   **Then** each takes at most half of what is left, so a later result
   always has some room.
3. **Given** no room left, **When** another result arrives, **Then**
   the model gets a short note in its place, telling it to answer with
   what it has.
4. **Given** a result that fits, **Then** it is handed over unchanged.

### User Story 3 - A message that can't fit is refused plainly (Priority: P2)

A person pastes something longer than the model takes. They get one
plain sentence saying the message is too long for this model, at once,
and the model isn't called.

**Independent Test**: with a limit of 2,048 tokens, a message of 30,000
characters gets that reply and no request reaches the router.

**Acceptance Scenarios**:

1. **Given** the instructions, the tools and the latest message alone
   exceed the limit with room for a reply, **When** the turn starts,
   **Then** the reply says the message is too long for this model, and
   no model call is made.

### User Story 4 - What the agent remembers gives way last but does give way (Priority: P3)

On a small model, the profile and recalled facts take at most a
quarter of the window. Recalled facts are dropped before profile
facts.

**Acceptance Scenarios**:

1. **Given** a memory block larger than a quarter of the window,
   **When** the turn's instructions are built, **Then** recalled facts
   are dropped from the end first, then profile facts from the end, and
   the gateway's identity block and the person's system text are never
   cut.

### Edge Cases

- The limit is `agent-main`'s, the alias every turn uses. A scheduled
  run and a long task's piece are turns like any other.
- The estimate is one token for every three bytes of UTF-8, as the
  gateway's is (specs/029). It over-counts for most languages.
- A limit set larger than the server really has: the model's own error
  reaches the person, as before.
- The runtime is untrusted. This budget is about a turn working, not
  about safety: no limit of the gateway's rests on it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `sesh up` MUST give each agent runtime its chat model's
  context limit, from `sesh.toml`'s `[context]`, as a non-secret
  setting.
- **FR-002**: With a limit known, a turn's first request MUST be within
  it by the runtime's estimate: instructions, memory block, tools'
  descriptions, the conversation sent, and a reserve for the reply.
- **FR-003**: The conversation MUST be cut to the newest messages that
  fit, always including the latest; a cut conversation MUST start at a
  person's message when there is one. At most half of the room left
  after the fixed parts goes to the conversation, and at most 400
  messages.
- **FR-004**: Each tool result of a turn MUST take at most half of the
  room then left; a result cut MUST end with a line saying so; with no
  room left the result MUST be replaced by a short note.
- **FR-005**: The memory block MUST take at most a quarter of the
  window: recalled facts are dropped first, then profile facts, each
  from the end.
- **FR-006**: When the instructions, tools and latest message can't fit
  with the reply's reserve, the runtime MUST answer with one plain
  sentence and MUST NOT call the model.
- **FR-007**: With no limit known, a turn MUST behave as before this
  feature.
- **FR-008**: Every rule above MUST have a test (constitution X).

## Success Criteria *(mandatory)*

- **SC-001**: On a model with a 4,096-token window, a turn over a long
  conversation with two 60,000-character tool results ends with an
  answer.
- **SC-002**: On a model with a 128,000-token window, a turn is sent at
  least ten times as much conversation as the old fixed cut allowed.

## Assumptions

- The reply's reserve is an eighth of the window, at least 256 and at
  most 4,096 tokens.
- Summarising dropped conversation is not part of this feature: what
  doesn't fit isn't sent.
- The person isn't told when older conversation was left out; that is
  how the cut already behaved. They are told when their message can't
  be answered, and the agent is told when a result was cut.
