# Feature Specification: Approvals that wait, and MCP elicitation

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-11-30

**Status**: Draft

**Input**: User description: "Let's do 60" (issue #60: approvals that wait, and MCP URL-mode elicitation; never form-mode approvals), together with the agreed design of issue #51 (the agent hears the outcome without repeating the call), which #60's first goal restates.

## Context

When an agent's call needs the person's yes (constitution V), the gateway
asks them, through the approval card in the chat (specs/015) and the ntfy
doorbell, and the agent's `execute` reply says "pending". Since ADR 0018
the gateway carries the call out itself when the person approves. But the
agent learns the outcome only by repeating the identical call, which is
wasteful and, on a small local model, unreliable: the agent may give up,
claim success, or try again in a way that asks the person twice.

The person is usually in the chat when the agent asks, and approves within
seconds. The reply can wait for them.

MCP also has a standard way for a server to ask the client for the
person's input: elicitation. Its form mode carries the answer back through
the client, which in sesh is the agent's runtime: untrusted (constitution
I), so a form answer can never be the person's decision. Its URL mode
sends the client a link to open and nothing comes back but "done". sesh's
runtime (specs/019) already declares URL mode.

## User Scenarios & Testing *(mandatory)*

The people involved are a household user chatting with their agent, and
the admin who sets the stack up.

### User Story 1 - One request, one answer (Priority: P1)

The person asks their agent to send an email. The agent's call needs
approval; the card appears in the chat and the phone buzzes. The person
taps Approve. The agent's reply then continues by itself and says the
email was sent, with what the gateway's call returned. The agent never
repeats the call.

**Why this priority**: It's the everyday path of every approval-gated
action (sends, calendar invites, feed adds, browser submits, uploads,
first logins), and it removes the step small models get wrong.

**Independent Test**: In the stack, a scripted agent makes a gated call
once; the test approves it on the card within the wait; the agent's same
reply reports the outcome, and the gateway's audit shows the call ran
once.

**Acceptance Scenarios**:

1. **Given** a gated call, **When** the person approves within the wait,
   **Then** the same `execute` reply carries the outcome ("done") and the
   call's result, and the call ran exactly once.
2. **Given** a gated call, **When** the person denies it within the wait,
   **Then** the same reply says it was denied, and nothing ran.
3. **Given** a gated call that ran and failed after approval, **When**
   the reply comes, **Then** it says it failed, with the reason the gateway
   recorded.
4. **Given** a gated call, **When** the person doesn't decide within the
   wait, **Then** the reply says "pending", as today, and the request stays
   open for its usual lifetime.
5. **Given** a script that made a gated call and then other calls,
   **When** the reply waits, **Then** the script itself is not held: it
   finished as today, and only the reply waits (the script's own deadline
   is unchanged).

---

### User Story 2 - A later decision reaches the agent unasked (Priority: P1)

The person decides after the wait, from their phone, while the agent has
moved on. The next time the agent runs anything, its reply starts with a
notice: "request a1b2 (mail.send): approved, done", or denied, failed or
expired. The agent can tell the person without repeating the call.

**Why this priority**: Without it, a decision made after the wait is still
only learnt by repeating the call, and the problem of User Story 1 comes
back for every slow decision.

**Independent Test**: In the stack, a gated call's wait passes; the test
approves it afterwards; the agent's next unrelated call returns its own
result and, before it, the notice for the earlier request, once.

**Acceptance Scenarios**:

1. **Given** a request decided after its wait, **When** the agent's next
   `execute` reply comes, **Then** it carries one notice per such request:
   its id, the call (connector and method), and the outcome, and for
   "done", the result.
2. **Given** a notice was carried, **When** the agent runs anything again,
   **Then** the same notice doesn't come again (it counted as the
   delivery), and repeating the original call asks the person anew, as for
   any delivered request today.
3. **Given** an agent that repeats the identical call instead, **When** the
   request was decided, **Then** that still returns the outcome once, as
   today (ADR 0018).
4. **Given** two agents of the same person, **When** one's request is
   decided, **Then** only that agent's next reply carries the notice.

---

### User Story 3 - The runtime is told it's waiting, and can't decide (Priority: P2)

While the reply waits, a runtime that declared URL-mode elicitation is
sent a standard MCP elicitation pointing at the request's status page.
The page shows only that the request is waiting for the person, and where
to decide: their chat card or their phone. Nothing in the link lets anyone
decide. Whatever the runtime answers, it changes nothing.

**Why this priority**: It lets standard MCP clients show that a call is
waiting on a person, without giving the untrusted runtime any authority.
The decision itself already has its channels.

**Independent Test**: In the stack, the runtime receives an elicitation
during a gated call; following its URL without the person's own approval
link shows a status page with no approve or deny control; an "accept"
from the runtime leaves the request pending; a runtime that declared no
elicitation gets none and the wait works the same.

**Acceptance Scenarios**:

1. **Given** a runtime that declared URL-mode elicitation, **When** its
   call waits for a decision, **Then** it receives one URL elicitation per
   request, whose URL carries no secret and whose page can't decide.
2. **Given** that elicitation, **When** the runtime answers accept,
   decline or cancel, **Then** the request's state doesn't change.
3. **Given** a client that declared only form-mode elicitation, or none,
   **When** its call waits, **Then** it receives no elicitation (sesh never
   sends form mode), and the wait works the same.
4. **Given** the request is decided, **When** the wait ends, **Then** the
   runtime is told the elicitation is complete.

---

### Edge Cases

- **Several gated calls in one script.** The reply waits for all of them,
  up to the same limit, and carries each one's outcome; those undecided
  stay pending.
- **The person stops the reply** while it waits (closes the chat): the
  wait ends; the request stays open, and its outcome arrives as a notice
  later.
- **The gateway restarts** during a wait: the reply fails as any reply
  does on a restart; the request survives (it's stored) and its outcome
  arrives as a notice.
- **A request expires** without a decision: its next notice says
  "expired", once.
- **A notice for a request whose result was erased** (held past
  `hold_until`, specs/012): the notice says the outcome without the
  result.
- **Approval channels unavailable** (no ntfy, no store): no wait; the
  reply says what it says today.
- **The eval suite**: replies wait too; scripted conversations that
  approve or deny within the wait get the outcome in one reply.

## Requirements *(mandatory)*

### Functional Requirements

**Waiting (US1)**

- **FR-001**: When an `execute` call made gated requests, the gateway's
  reply MUST wait for their decisions, after the script has finished, for
  at most a configurable time (default 60 seconds).
- **FR-002**: When every such request is decided and, if approved, carried
  out within the wait, the reply MUST carry each outcome (done, denied,
  failed) and, for done, the result the call returned, and the outcome
  MUST count as delivered (ADR 0018).
- **FR-003**: When the wait ends first, the reply MUST say pending, as
  today, for the undecided requests, and carry the outcomes of those that
  were decided.
- **FR-004**: The script's deadline MUST NOT include the wait.
- **FR-005**: The wait MUST end early when the client disconnects.

**Notices (US2)**

- **FR-006**: An agent's next `execute` reply MUST carry a notice for each
  of its requests that were decided (or expired) and not yet delivered:
  the request id, the call, the outcome and, for done, the result if still
  held. The notice MUST count as the delivery.
- **FR-007**: Notices MUST go only to the agent that made the request.
- **FR-008**: Repeating the identical call MUST keep working as today.

**Elicitation (US3)**

- **FR-009**: During a wait, a client that declared URL-mode elicitation
  MUST receive one URL elicitation per waiting request, to a status page on
  the approvals listener that names the request and the call and says where
  to decide. The URL MUST carry no secret, and the page MUST offer no way to
  decide.
- **FR-010**: The gateway MUST NOT send form-mode elicitation, and MUST NOT
  treat any elicitation answer as a decision.
- **FR-011**: When a waited-for request is decided, the gateway MUST tell
  the client the elicitation is complete.

**Runtime (specs/019)**

- **FR-012**: The agent runtime's calls to the gateway MUST allow for the
  wait (its MCP request timeout above the script deadline plus the wait).

**Tests (constitution X)**

- **FR-013**: Every rule above MUST have a test, including the negative
  ones: an elicitation answer changes nothing; the status page can't
  decide; a notice goes to no other agent; a notice comes once; the
  script's deadline is unchanged.
- **FR-014**: The eval suite MUST gain a task in which the model never
  repeats a gated call and must still report its outcome correctly (#51).

### Key Entities

- **Wait**: the time an `execute` reply holds for decisions on the
  requests its script made. A gateway setting.
- **Notice**: an outcome handed to the agent in its next reply, counted as
  the request's delivery.
- **Status page**: a page on the approvals listener for one request, by
  id, that shows it's waiting and where to decide. No capability.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A gated call approved within the wait is reported by the
  agent in the same reply, with 0 repeated calls, in 100% of the stack's
  scripted runs.
- **SC-002**: A request decided after the wait reaches its agent's next
  reply exactly once, in 100% of runs, and reaches no other agent.
- **SC-003**: 0 requests change state because of an elicitation answer,
  and 0 status pages offer a way to decide.
- **SC-004**: The eval suite's no-repeat task passes against the stub
  model's scripted conversation.

## Assumptions

- **Scope:** #51's agreed design (the wait and the notices) and #60 (the
  wait and URL elicitation) are one feature; both close with it.
- **The default wait is 60 seconds**, as #51 agreed. Open WebUI's upstream
  timeout (5 minutes) is well above it.
- **The script isn't paused.** The gated call inside the script still
  returns "pending" to the script, as today; only the reply waits. A
  script that needs the result to go on is the agent's next step, informed
  by the reply.
- **The elicitation is a courtesy**, not a channel: the card and ntfy stay
  the only ways to decide (constitution V). A client that opens the status
  page learns nothing it couldn't from the reply.
- **ADRs:** a new ADR amends ADR 0018 (a notice is a delivery) and ADR
  0007 (the reply waits); no principle changes.
