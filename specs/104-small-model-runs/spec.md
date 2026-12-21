# Feature Specification: Runs that fit a small local model

**Feature Branch**: `claude/project-thread-tpa8mp`

**Created**: 2026-12-21

**Status**: Draft

**Input**: The owner, 2026-12-21, "Start phase 2" of the fixes from the
architectural reviews of main at b382f46 (Claude's and Astra's, in the
owner's channel): make sesh work well on the reference model, a Qwen
mixture-of-experts served by oMLX on one Mac. Phase 2 was described as:
each agent's background work runs on its own, so one person's job
doesn't hold up another's; a chat goes ahead of background work; a job
step gets only the tools it needs; the clock line moves out of the
system prompt; a step that runs out of time isn't a failed try. The
owner: "please remember to always use speckit".

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A chat doesn't wait behind background work (Priority: P1)

RJ's agent is in the middle of a job step when RJ sends it a message.
Today the chat waits, showing nothing, until the step's run ends: up to
five minutes on a slow local model. With this change the background run
stops at once, the chat starts within seconds, and the job picks the step
up again later without counting it as a failed try.

**Why this priority**: a silent wait of minutes reads as broken; the
chat is what the person sees.

**Independent Test**: start a background run whose runtime doesn't
answer, then start a chat for the same agent; the chat starts within a
second and the run ends as having made way.

**Acceptance Scenarios**:

1. **Given** an agent's background run in progress, **When** the person
   sends that agent a chat, **Then** the background run ends having made
   way for the chat, and the chat starts without waiting for the run's
   time limit.
2. **Given** a job step's run that made way for a chat, **When** the job
   is judged, **Then** the sitting is not counted as a try, and the step
   runs again in a later sitting.
3. **Given** a scheduled run that made way for a chat, **When** it ends,
   **Then** nothing is posted for it, and it is handled as a run cut
   short by its time limit is today.
4. **Given** another agent's background run, **When** the person chats
   with their own agent, **Then** the other run is not stopped.

---

### User Story 2 - One person's job doesn't hold up another's (Priority: P1)

RJ's wife's schedule is due while RJ's agent works a long job step. Today
the scheduler's pass waits for every run it started, so her schedule
waits for his step. With this change each due run starts as soon as its
own agent is free.

**Why this priority**: two people share one install; one person's long
job must not delay the other's.

**Independent Test**: one agent's run that doesn't end, and another
agent's work due; the second starts while the first still runs.

**Acceptance Scenarios**:

1. **Given** agent A's background run still in progress, **When** agent
   B's work comes due, **Then** B's run starts at the next pass, without
   waiting for A's run.
2. **Given** agent A's background run in progress, **When** a pass runs,
   **Then** no second background run starts for A (one run per agent,
   unchanged).

---

### User Story 3 - A job step sees only the tools it may use (Priority: P2)

A job's Final Review may call no tool, and a `do` step may change only
its named tool, yet today both are sent the agent's whole tool list,
about 13,700 tokens, on every sitting. With this change a job's run is
sent only the tools its step may use: none for Final Review; the reads
and its named tool (and `execute`, where the agent has scripts) for a
`do` step; the reads (and `execute`) for any other step.

**Why this priority**: the prompt is re-read on every model step; on a
local model that is most of a sitting's time.

**Independent Test**: the request the gateway sends for a job's run
names the tools allowed; the runtime keeps only those.

**Acceptance Scenarios**:

1. **Given** a job at its Final Review, **When** its run starts, **Then**
   the runtime is told to offer no tool.
2. **Given** a job at a `do` step naming one change, **When** its run
   starts, **Then** the runtime is told to offer the agent's reads, that
   change and `execute` (if granted), and nothing else.
3. **Given** a chat's or a schedule's run, **When** it starts, **Then**
   the runtime offers every tool the agent has, as today.
4. **Given** a tool left off the list, **When** the model calls it
   anyway, **Then** the gateway refuses it as today (the list is a
   saving, not the control).

---

### User Story 4 - The prompt's fixed part stays the same between turns (Priority: P2)

The identity block, which carries the time to the minute, is sent as
the system prompt, ahead of the tool list in the model's template, so a
prompt cache can't keep the tool list from one minute to the next. With
this change the time is sent with the latest user turn, and the system
prompt changes only when the agent or the person changes. A job's
"so far" notes, which hold text the agent read, move out of the system
prompt too.

**Why this priority**: the system prompt and tool list are the longest
fixed part of each request.

**Independent Test**: two identity blocks built a minute apart are equal;
the time and the notes are in the request's latest user turn.

**Acceptance Scenarios**:

1. **Given** two runs a minute apart for the same agent, **When** their
   system prompts are built, **Then** they are the same.
2. **Given** a chat or a background run, **When** its request is built,
   **Then** the current time and zone are at the start of the latest
   user turn, as the gateway's own line.
3. **Given** a job's run, **When** its request is built, **Then** its
   "so far" notes are in the user turn, under the untrusted heading,
   never in the system prompt.

---

### User Story 5 - A slow step isn't a failed step (Priority: P2)

A job step's sitting runs into the five-minute limit because the local
model is slow. Today that counts as a failed try, and two leave the job
stuck. With this change a sitting cut short by its time limit gets
another sitting, within the three a try may have, before it counts.

**Independent Test**: a job step whose sitting ends at its time limit
is given another sitting, not a failed try.

**Acceptance Scenarios**:

1. **Given** a step's first sitting ended by its time limit, **When** the
   job is judged, **Then** the step gets another sitting and its tries
   are unchanged.
2. **Given** a step's third sitting of a try ended by its time limit,
   **When** the job is judged, **Then** it counts as a failed try, as
   today.

### Edge Cases

- A chat arrives while a background run's tool call is being made: the
  call finishes in the kernel as today (a call under way is finished,
  unwatched); its result reaches no model.
- A chat arrives while a background run waits for the person's yes:
  that run has already ended as waiting; nothing to stop.
- Two chats arrive for one agent at once: one waits for the other, as
  today; neither stops the other.
- A job whose step made way three times in a row: none is a try or one
  of the try's sittings; the job's own count of sittings still bounds it,
  as for a sitting that waited for the person.
- A job at a `wait` step: it runs no model (a look), so it never makes
  way.
- An agent without scripts: `execute` is never on its list.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: When a chat for an agent starts while that agent's
  background run is in progress, the gateway MUST end the background run
  at once as having made way, and the chat MUST start without waiting
  for the run's time limit.
- **FR-002**: A run that made way MUST NOT count as a try of a job's
  step, nor as one of the try's sittings; it counts among the job's
  sittings as a run that waited for the person does, and the step MUST
  run again in a later sitting.
- **FR-003**: A scheduled run that made way MUST end as one cut short by
  its time limit does today, and post nothing.
- **FR-004**: The scheduler MUST start a due run for an agent whose own
  background run isn't in progress, whether or not other agents' runs
  are; one background run per agent and none during that agent's chat
  stay as they are.
- **FR-005**: For a job's run, the gateway MUST tell the runtime which
  tools to offer: none at Final Review; the agent's reads (with the
  notes of sesh's own a job allows in any step), the step's named change
  and `execute` (if granted) at a `do` step; the same reads and notes
  and `execute` (if granted) at any other step; never the job's own
  tools. For any other run
  it MUST tell the runtime nothing, and every tool is offered as today.
- **FR-006**: The runtime MUST offer only the tools the gateway named,
  when it names any. The gateway's own refusal of a call outside the
  step stays the control.
- **FR-007**: The identity block MUST NOT carry the current time; the
  gateway's line with the time and zone MUST open the latest user turn
  of every chat and background run.
- **FR-008**: A job's "so far" notes MUST reach the model in the user
  turn, under the untrusted heading, not in the system prompt.
- **FR-009**: A job step's sitting cut short by its time limit MUST get
  another sitting before it counts as a try, within the sittings a try
  may have; the last one counts as a failed try, as today.

### Key Entities

- **A run's end**: finished, waiting, cut short by its time limit,
  failed, cancelled, and now **made way** (for a chat).
- **A run's tools**: what a run's source says the runtime may offer:
  every tool, none, or the reads with a named change.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A chat that arrives during its agent's background run
  starts within 2 seconds in the test harness, where today it waits for
  the run's end or its 5-minute limit.
- **SC-002**: A second agent's due run starts while a first agent's run
  is still in progress, in the test harness.
- **SC-003**: A Final Review's request offers 0 tools, and a `do` step's
  offers only the reads, its change and `execute`.
- **SC-004**: The system prompt of two requests a minute apart is
  byte-for-byte the same.
- **SC-005**: A sitting cut short by its time limit leaves the step's
  tries unchanged.
- **SC-006**: `make check` and every CI stack group pass; the owner runs
  `sesh eval` on the reference Mac afterwards (his to do).

## Assumptions

- The reference model's template places the system prompt before the
  tool list, so a system prompt that changes every minute defeats a
  prompt cache (inferred from Qwen's chat template; not measured here).
- Stopping a background run drops the gateway's request to the runtime;
  workerd stops the turn when its request is dropped (to be confirmed in
  the stack tests).
- A schedule's run that made way has no retry of its own today; it waits
  for its next time, as a run cut short by its limit does.
- Only the runtime sees the tool names; it is untrusted, and the
  gateway's refusal of a call outside the step stays the control.

## Clarifications

### Session 2026-12-21

The most conservative reasonable answer to each open question, listed in
the pull request as the owner's to change.

- Q: Should the person be told in the chat that a background step was
  stopped for them? → A: No new text. The chat starts within seconds,
  and the job's card already shows the step as running; the gateway
  writes no words beside the chat's own.
- Q: Should a schedule's run that made way run again soon? → A: Not in
  this spec; it is handled as a run cut short by its limit. A retry can
  follow if one is missed in use.
- Q: Should chat runs get a smaller tool list too? → A: No: a chat may
  need any tool, and routing by the request's complexity is its own
  spec.
- Q: Does a job's own tools (`job_*`) stay on a step's list? → A: No: a
  job's run refuses them today ("already"), so they are left off.
- Q: Does a made-way sitting have its own limit? → A: It is handled as
  a sitting that waited for the person: not a try, but counted in the
  job's own sittings. A person chatting often never makes a job fail.
