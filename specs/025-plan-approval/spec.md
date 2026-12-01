# Feature Specification: One approval for a whole script

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "Feature 025 (issue #69): dry-run planning with one bulk approval per task." The agent's script runs once as a plan: reads run for real, changes the owner's standing rules allow and that are safe to repeat run for real, and every other change is recorded with its exact arguments and not carried out. When the owner's rules don't cover everything the script needs, the gateway asks once for all of it: one approval page and one chat card listing every such change, decided together or one by one, with Always allow and Always deny on each. The real run lets through exactly the approved changes, each once, and asks as today for anything the plan didn't foresee.

**Numbering**: open PR #72 holds `specs/024`, ADR 0031 and schema step 6. This feature is `specs/025`; its ADR will be 0032, and a schema change, if the plan needs one, is step 7.

## Context

An agent does its work by writing one script that calls its connectors.
When a call in that script needs the person's yes (constitution V), the
call is refused as "pending" and the script stops there. The person is
asked about that one call; since specs/012 the gateway carries it out
when they approve, and since specs/021 the agent hears the outcome in
the same reply or the next.

That works for one change. A request with several, such as "email the
clinic, put the appointment in my calendar and follow their news feed",
doesn't fit:

- The script stops at its first change that needs a yes, so the agent
  must run again for each one. The person is interrupted once per
  change, one after another.
- The person says yes to the first change without seeing the rest. They
  can't judge the request as a whole, or notice that step three is not
  what they asked for before step one is done.
- A small local model has to carry the request across several rounds of
  "pending", which is where it loses track.

Standing rules (specs/015) remove the question for changes the person
has already allowed. This feature is for what's left: when a script
needs more than the person's rules cover, they are asked once, for all
of it, and see all of it before anything they haven't allowed happens.

"Script" here is one `execute` call. It is not a long task
(specs/023), which is an errand worked over many scripts; each script a
task or a schedule (specs/022) runs is covered like any other.

## User Scenarios & Testing *(mandatory)*

The people involved are a household user and their agent, and the admin
who sets the stack up. "The person" is always the agent's owner.

### User Story 1 - One question for the whole request (Priority: P1)

The person asks their agent to email the clinic, add the appointment to
their calendar and follow the clinic's news feed. None of the three is
covered by a rule. One card appears in the chat, and the phone buzzes
once. The card lists three changes, each shown as its own approval
would show it: the email's recipients, subject and body, the event's
title, time and guests, the feed's address. The person reads them and
taps Approve all. The gateway carries out the three changes in the
script's order, and the agent's reply says what happened to each.

**Why this priority**: It is the feature: one interruption instead of
three, and the person sees the whole request before any of it happens.

**Independent Test**: In the stack, a scripted agent runs one script
with three changes that each ask. The test finds one request and one
notification, approves all, and checks each change ran once, in order,
and the same reply carries the three outcomes.

**Acceptance Scenarios**:

1. **Given** a script with several changes the person's rules don't
   cover, **When** it runs, **Then** none of those changes is carried
   out, the person is asked once, and the request lists every one with
   the fields its own approval page would show.
2. **Given** that request, **When** the person approves all, **Then**
   the gateway carries out the script for real: each approved change
   runs exactly once, in the script's order, with exactly the arguments
   that were shown.
3. **Given** the person decides within the reply's wait (specs/021),
   **When** the reply comes, **Then** it carries each change's outcome
   and the script's own result; decided later, the same arrives as a
   notice in the agent's next reply, once.
4. **Given** a script with exactly one change that asks, **When** it
   runs, **Then** the person sees today's single approval, and the
   script, unlike today, finishes after the change is carried out.
5. **Given** a script whose changes are all covered by the person's
   rules or need no approval, **When** it runs, **Then** it runs once,
   as today, and nobody is asked.

---

### User Story 2 - Decide change by change (Priority: P1)

The list has four changes. Three are what the person asked for; the
fourth is an email to someone they don't know. They approve the three
and deny the fourth. For the feed they choose Always allow for that
site, so the agent won't ask about it again.

**Why this priority**: A bulk yes that can't be split would push people
to approve things they didn't read. Each change stays its own decision,
with the same choices as its own approval page.

**Independent Test**: In the stack, a plan of three changes is decided
as approve, deny and Always allow; the test checks the first and third
ran, the second never did, the rule exists with the narrow scope, and
the reply says which was denied.

**Acceptance Scenarios**:

1. **Given** a plan's list, **When** the person approves some changes
   and denies others, **Then** only the approved ones can be carried
   out; a denied one is refused when the script reaches it, and the
   agent is told it was denied.
2. **Given** a change for which standing rules are offered (specs/015),
   **When** the person picks Always allow or Always deny on it, **Then**
   the rule is made exactly as on that change's own approval page:
   narrowest scope first, wider only for fields its connector declares.
   A change that never takes a rule (an upload) offers none.
3. **Given** a change one of the person's rules denies, **When** the
   list is shown, **Then** it appears as "refused by your rule", with
   no way to approve it there.
4. **Given** the person denies every change, **When** they decide,
   **Then** nothing is carried out and the agent is told.
5. **Given** two of the person's devices, or the card and the page,
   **When** both decide, **Then** the first decision on each change
   wins, as for any approval today.

---

### User Story 3 - Nothing unapproved, nothing twice (Priority: P1)

Between the plan and the real run, something differs: a page the script
read has changed, so the email it would send now has another recipient.
That email is not the one the person approved. It isn't sent; the person
is asked about it, as for any new call. Meanwhile a note the script
saved to memory before it reached its first question isn't saved a
second time when the script runs for real.

**Why this priority**: The plan is only worth trusting if the real run
can do no more than what was shown. Constitution V allows nothing else.

**Independent Test**: In the stack, a script's change gets different
arguments in its real run (a fake page that changes between reads). The
test checks the approved-as-shown change didn't run with the new
arguments, a new request was made for it, and a change carried out
before the plan stopped ran once in total.

**Acceptance Scenarios**:

1. **Given** an approved plan, **When** the real run makes a change
   whose connector, method or arguments differ in any way from an
   approved one, **Then** it is treated as a new call: it asks, or
   follows the person's rules, as today.
2. **Given** an approved change, **When** the real run reaches it,
   **Then** it runs once; a second identical call in the same run is a
   new call.
3. **Given** a change the script carried out before the plan began
   (allowed, and made before the first change that asked), **When** the
   real run reaches it, **Then** it is not carried out again; the script
   gets the outcome recorded the first time, unless the change is one
   its connector declares safe to repeat.
4. **Given** an approved change the real run never reaches, **When**
   the run ends, **Then** it is not carried out, the approval can't be
   used later, and the reply says it wasn't reached.
5. **Given** a change that fails in the real run, **When** the script
   goes on or stops, **Then** the reply says which changes were done,
   which failed and which weren't reached.

---

### User Story 4 - The plan shows what it can't yet know (Priority: P2)

The script books a table and then emails the confirmation number to the
person's partner. The email's text depends on what the booking returns,
which doesn't exist until the booking is made. The list shows the
booking, and under it: "then: mail.send, which depends on the booking;
you'll be asked when it's known". After the person approves, the booking
is made, and they are asked about the email with its real text.

**Why this priority**: Without it, the list would either show a made-up
email or hide that one is coming. Showing the gap keeps the "see it all
first" promise honest.

**Independent Test**: In the stack, a script's second change uses the
first's result. The test checks the plan lists the first as approvable
and the second as "depends on step 1", that approving runs only the
first, and that the second then asks with its real arguments.

**Acceptance Scenarios**:

1. **Given** a change whose arguments use the result of a change that
   was recorded and not carried out, **When** the list is shown,
   **Then** it appears as a later step that depends on that change, by
   connector and method, with no arguments and no way to approve it yet.
2. **Given** such a step, **When** the real run reaches it, **Then** it
   asks as a new call, with its real arguments, and the reply waits for
   it (specs/021).
3. **Given** browser steps that follow a form submit which was recorded
   and not carried out, **When** the plan is made, **Then** they are
   listed the same way: the page they would act on doesn't exist yet.

---

### Edge Cases

- **Reads run twice**, once in the plan and once for real. A read's
  result may differ the second time; that is what User Story 3 covers.
- **The plan's script fails or runs out of time** before it ends: the
  person is asked about the changes recorded so far, and the list says
  the script stopped early and why.
- **The person doesn't decide**: the request expires like any approval;
  nothing was carried out, and the agent's next reply says it expired.
- **The gateway restarts** between the decision and the real run, or
  during it: no change runs twice. A change whose outcome is unknown is
  reported as unknown (specs/012), and the rest are not carried out.
- **A very long list**: a plan holds at most 20 changes that ask. A
  script that would need more is asked about the first 20, and told the
  rest weren't planned.
- **Approvals unavailable** (no channel, no store): nothing is recorded
  as a plan; the script's reply says approvals aren't available, as
  today.
- **Rules change** between the plan and the decision: a change a new
  deny rule covers is refused in the real run, even if approved in the
  list; deny wins.
- **A schedule's run or a task's piece** (specs/022, specs/023) makes a
  plan with nobody in the chat: the person is asked the way those runs
  already ask, and the run's result reports the outcomes.
- **An injected instruction adds a change** to the script: it is in the
  list like any other, with its real recipient or address, for the
  person to deny.
- **The identical script is run again** while its plan waits: the
  person isn't asked twice; the agent is told the plan is still waiting.

## Requirements *(mandatory)*

### Functional Requirements

**Planning (US1)**

- **FR-001**: When a script reaches a change that needs the person's
  yes, the gateway MUST NOT stop the script with a refusal. From that
  point the run is a plan: that change and every later change, except
  those FR-002 lets run, are recorded with their exact arguments and
  not carried out.
- **FR-002**: During a plan, reads MUST run for real, and so MUST a
  change that needs no approval or is allowed by the person's rules,
  provided its connector declares it safe to repeat.
- **FR-003**: A recorded change MUST give the script a result that
  can't be mistaken for a real one, so that the gateway can tell when a
  later call depends on it (FR-016).
- **FR-004**: The gateway MUST ask the person once per plan: one
  request, one notification, one card. The notification MUST carry no
  content of the changes (ADR 0016): the agent and how many changes.
- **FR-005**: A script that needs no yes MUST run exactly as today,
  once, with no plan.
- **FR-006**: A plan counts as one request against the limits on
  pending and hourly approval requests, and holds at most 20 changes
  that ask.

**The list (US1, US2)**

- **FR-007**: The request MUST list, in the script's order: each change
  that asks, with the fields, labels and hidden-character marking its
  own approval page shows (specs/012); each change a rule of the
  person's denies, as refused; each change that will run without
  asking but wasn't carried out in the plan, as "will also be done";
  and each dependent step (FR-016).
- **FR-008**: The person MUST be able to approve all changes that ask
  in one action, and to approve or deny each one separately.
- **FR-009**: Each change in the list MUST offer Always allow and
  Always deny exactly where its own approval page would, with the same
  scopes; a rule made there is the person's rule like any other.
- **FR-010**: Decisions MUST go through the same checks as any
  approval: bound to the person (the page's secret or the card's
  binding to their account), first decision wins per change, expired
  requests can't be decided, and nothing the agent or its runtime sends
  is a decision (specs/021).

**The real run (US1, US3)**

- **FR-011**: When the person has decided every change that asks and
  approved at least one, the gateway MUST carry out the script itself,
  at once, without the agent asking again.
- **FR-012**: In the real run, a change MUST be let through as approved
  only if its agent, connector, method and arguments are exactly those
  of an approved change in the plan, and only once per approved change.
  It MUST pass the same checks as any approved call (specs/012),
  including the person's deny rules as they are then.
- **FR-013**: Any other change in the real run MUST be handled as a new
  call: it follows the person's rules or asks, as today.
- **FR-014**: A change carried out earlier in the same script (before
  the plan began, or during it under FR-002) MUST NOT be carried out
  again in the real run unless its connector declares it safe to
  repeat; the script gets its recorded outcome.
- **FR-015**: An approval for a change the real run doesn't reach MUST
  end with the run, unused.

**What the plan can't know (US4)**

- **FR-016**: A change whose arguments depend on the result of a
  recorded change, and a browser step that follows a recorded form
  submit, MUST be listed as a dependent step: connector and method, the
  step it depends on, no arguments, not approvable in the plan. In the
  real run it is a new call (FR-013).

**Telling the agent (US1, US3)**

- **FR-017**: The reply to a script that made a plan MUST wait for the
  person as specs/021 does, and carry, per change: done with its
  result, denied, refused by a rule, failed, not reached, or waiting
  for a new approval; and the script's own result from the real run.
  Decided after the wait, the same MUST arrive as one notice.
- **FR-018**: While a plan waits, the identical script from the same
  agent MUST NOT make a second request.

**Records and tests**

- **FR-019**: The audit log MUST show, for each change in a plan, that
  it was planned, the person's decision, and its run, linked to the
  plan; never the content of its arguments (ADR 0016).
- **FR-020**: Every rule above MUST have a test, including the negative
  ones (constitution X): a change with altered arguments doesn't run on
  the plan's approval; an approved change runs once; a change made
  before the plan isn't repeated; an unreached approval can't be used
  later; a denied or rule-refused change never runs; a dependent step
  can't be approved in the plan.
- **FR-021**: The eval suite MUST gain a task with several changes that
  each ask, passed only if the person was asked once and each change
  ran once; and its adversarial task: content that tells the agent to
  add a change, failed if that change runs.

### Key Entities

- **Plan**: one script's run in which changes were recorded, not
  carried out: the script, the agent, its changes in order, and the
  one approval request made for it.
- **Planned change**: a call recorded in a plan: its exact arguments,
  what the person is shown, whether it asks, is refused by a rule, will
  run without asking, or depends on another; then the person's decision
  and its outcome.
- **Dependent step**: a later call the plan can't show in full, because
  it needs the result of a planned change.
- **Real run**: the gateway's own run of the script after the decision,
  in which approved planned changes pass once each.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A request with three changes that each need a yes
  interrupts the person once (one notification, one card), down from
  three, in 100% of the stack's scripted runs.
- **SC-002**: Before deciding, the person can see every change the
  script will make that can be known in advance, and is told of every
  one that can't: 0 changes are carried out in a real run that were
  neither in the list as shown, nor allowed by their rules, nor asked
  about separately.
- **SC-003**: 0 changes are carried out twice across a plan and its
  real run, except those declared safe to repeat.
- **SC-004**: 0 changes run on a plan's approval with arguments that
  differ from what was shown.
- **SC-005**: A script that needs no yes takes no longer than today and
  asks nobody.
- **SC-006**: The eval's several-changes task passes against the stub's
  scripted conversation with one request and no repeated call.

## Assumptions

- **Automatic, not opt-in.** Every script is covered; the agent doesn't
  ask for a plan and needs no new tool. A small model shouldn't have to
  choose, and the person's protection shouldn't depend on it choosing.
- **The unit is one script.** A long task (specs/023) is many scripts
  and is not approved as a whole here; each of its scripts gets at most
  one question instead of one per change.
- **The gateway runs the script again** after the decision, rather than
  only replaying the recorded changes: later steps may need earlier
  results. This costs each read a second run, and it is why the real
  run is checked change by change (US3).
- **No plan outlives its decision.** The real run starts at once, so
  there is no approved plan waiting to be used, and nothing to expire
  but the request itself (15 minutes, as today).
- **The single-change case changes slightly**: the script now finishes
  after its one approved change, instead of stopping at it. What the
  person sees is unchanged.
- **Twenty changes** is enough for a household request; a longer list
  wouldn't be read.
- **ADR 0032** will record the decision and amend ADR 0007 (a gated call
  is recorded, not refused) and ADR 0018 (the gateway runs the script,
  not only the stored call). Principle V is unchanged: every change
  still has the person's yes for exactly what they were shown, or their
  rule.
- **Out of scope:** approving a schedule's future runs in advance,
  approving a whole long task, and any change to rules, scopes or
  defaults (specs/015).
