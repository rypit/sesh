# Feature Specification: Big jobs and one approval for many changes

**Feature Branch**: `claude/project-thread-ecgzwy`
**Created**: 2026-12-19
**Status**: Draft
**Input**: The owner, 2026-12-19, after a job that was to bring a
spreadsheet's addresses into his Google contacts: "jobs should have the
ability to bulk request permissions, granted only for that job", "a dry
run could be used to determine the total scope of permissions", and
then "I don't want to bloat the mcp. I need a general solution that
allows a job to reach to codemode, where actions can be scripted";
"steps can be any tool call not just scripts"; scripts "really shine
when complex composition filtering or bulk actions would be needed";
on storage, "Slimmer yes markdown no". The design was agreed in the
"Big jobs and approving many changes at once" document; the owner
asked for it to be taken through the spec kit to a pull request.

## Why

A job (specs/093) can't make 240 changes today, by construction:

- each change that asks the person makes one ask and one card, so 240
  changes are 240 cards, and a run holds at most a few pending asks;
- a sitting has 10 calls (`SittingSettings::calls`), and a script 50
  calls in 30 seconds (`gateway.max_calls`, `deadline_secs`), so even a
  script can't read and change 240 contacts in one sitting;
- a `do` step is proven by its first change, so the step ends after
  one.

The owner wants one general way, not a bulk tool per feature: a job's
`do` step works as it does now, with any tool or a script, and the
changes it would make are **listed instead of made**. The person
approves the list once, on one card that shows every change, and the
gateway makes the ticked ones itself, with no model. The yes is for
that job's list only.

## Clarifications

### Session 2026-12-19

The owner's picks from the design document, and the most conservative
reasonable choice for each question he didn't answer, with its reason.
The pull request lists every one as his to change.

- Q: Which changes are listed? → A: Only those whose declaration says
  so (`InJob::Listed`). The first are `google_contacts.add` and
  `google_contacts.change`. A mail's send, a remove, the browser and
  memory are never listed: a send speaks for the person, a remove
  can't be undone, and a page or a note needs no list.
- Q: When does the person see the list? → A: When the sitting that
  listed it ends: one ask for the whole list, which the job waits on as
  it waits on any ask. A list is never shown half made.
- Q: Does a standing rule still apply to a listed change? → A: Yes. A
  rule that refuses still refuses, before anything is listed; a rule
  that allows makes the change at once, as in a chat. Neither contacts
  change takes a rule (AGENTS.md), so for them every change is listed.
- Q: How big can a list be? → A: 500 rows (`list_max`); the 501st
  listed call is refused with a line that says so. A step that needs
  more is two steps.
- Q: What does the person see for each row? → A: What the change is
  about now, read by the action's own listing (`Listing::before`) when the list is
  closed, and the change's fields as its ask card shows them. That
  "before" is kept with the row and read again just before the row is
  made: if it differs, the row is skipped as changed since it was
  approved, and never made against what the person didn't see.
- Q: May the person leave rows out? → A: Yes: every row is ticked, the
  person unticks any, and only ticked rows are made. A row whose
  "before" couldn't be read is shown unticked, with a line saying so.
- Q: How long does a list wait? → A: Seven days (`list_ttl_secs`),
  longer than a call's ask, because the person approves a big list
  when they have time; the job waits on it as it waits on any ask.
- Q: Does a script get more calls in a job? → A: Yes. In a job's run
  one execution may make up to `gateway.job_max_calls` calls (default
  500, at most 2000) within `gateway.job_deadline_secs` (default 180
  seconds, at most 240, under the runtime's tool timeout). Outside a
  job a script keeps 50 calls in 30 seconds. A script's calls still
  don't count against the sitting's 10.
- Q: What is kept? → A: One row per listed change in one core table:
  the change's arguments, its digest, the "before" and where it
  stands. A list's rows are deleted 30 days after the list ends.
  Nothing is written to a file; no markdown copy. Each change made
  writes one audit row, as any change does; listing writes one audit
  row per row, as an ask does.
- Q: How is the step proven? → A: By the list: its ask's entry in the
  sitting's record is settled `done` when at least one ticked row was
  made, and the job page holds how many were made, skipped, failed and
  left unticked. A list of which nothing was made leaves the step
  unproven, as a declined ask does.
- Q: Does a change made from the list count as made for the job's
  guard against making a change twice (specs/093 FR-038)? → A: Yes: a
  later sitting's same call is answered "already done" and not listed
  again.

## User Scenarios & Testing

### User Story 1 - A job lists its changes and the person approves them once (Priority: P1)

A job's `do` step names `google_contacts_change`. Its sitting reads the
sheet and the contacts in a script and calls the change once for each
contact whose address differs. Each call is listed, not made, and
answered with how many are listed so far. When the sitting ends, the
person is asked once, on one card with every row; the job waits.

**Independent Test**: On the test feature, a job's run calls a listed
change three times; the calls are listed and nothing is changed; when
the run ends there is one ask with three rows and the job waits.

**Acceptance Scenarios**:

1. **Given** a job whose step names a listed change, **When** its run
   calls it three times with different arguments, **Then** nothing is
   changed, each call is answered "listed" with the count so far, and
   each is audited once.
2. **Given** the same call listed twice in one sitting, **When** it is
   called the second time, **Then** it is answered "listed" and the
   list still holds one row for it.
3. **Given** a sitting that listed rows, **When** it ends, **Then** one
   ask is made for the list, its run ends waiting on it, and the
   person is told once.
4. **Given** a chat's run, **When** the same change is called, **Then**
   it asks as it does today: lists are a job's only.
5. **Given** a listed change in a job's step that names another tool,
   **When** it is called, **Then** it is neither listed nor made
   (specs/093 FR-059).
6. **Given** a person's standing rule that refuses the change, **When**
   it is called in a job, **Then** it is refused, not listed.

### User Story 2 - The person sees every row and unticks some (Priority: P1)

**Acceptance Scenarios**:

1. **Given** a list's ask, **When** its card is drawn, **Then** it
   shows who asks, the job, how many changes, and one ticked row for
   each change with what it is about now and what becomes of it; every
   word from outside is outside text.
2. **Given** that card, **When** the person unticks rows and presses
   the yes, **Then** only the ticked rows are made, in order, each as
   its own change through the kernel (re-checked, audited), and the
   unticked ones are kept as unticked.
3. **Given** a row whose "before" changed after the card was drawn,
   **When** the list is made, **Then** that row is skipped as changed
   and the others are made.
4. **Given** the card, **When** the person says no, **Then** nothing is
   made and the job's step is not proven.
5. **Given** a list's ask, **When** anyone but its owner answers it,
   **Then** it is refused (as any ask).

### User Story 3 - The job goes on from the list (Priority: P1)

**Acceptance Scenarios**:

1. **Given** a list with some rows made, **When** the job's next run
   is due, **Then** the step is proven and the page says how many were
   made, skipped, failed and left unticked.
2. **Given** a change made from the list, **When** a later sitting of
   the same job makes the same call, **Then** it is answered "already
   done" and neither listed nor made.

### User Story 4 - A script in a job may do the whole step (Priority: P1)

**Acceptance Scenarios**:

1. **Given** a job's run, **When** a script makes 200 calls, **Then**
   none is refused for the script's call count.
2. **Given** a chat's run, **When** a script makes its 51st call,
   **Then** it is refused as today.

### User Story 5 - The agent knows when work is a job (Priority: P2)

**Acceptance Scenarios**:

1. **Given** the tool list, **When** an agent reads `job_start`'s
   words, **Then** they say that a change to many things is a job, and
   that its `do` step's changes are put to the person as one list.

### Edge Cases

- A listed call whose arguments the action refuses is refused, not
  listed.
- A list is closed only by the run that listed it; a run cancelled
  before it ends leaves its rows unlisted and they are deleted with the
  list's other rows when its job ends.
- A list's ask counts as one ask against the person's limits (threat
  model F29).
- The list's yes is the person's in their signed-in chat, as every
  ask's is (threat model F6).
- A row that fails or is refused when it is made doesn't stop the
  rest; the job page counts it.

## Requirements

### Functional Requirements

- **FR-001**: A change may declare that, in a job's `do` step that
  names its tool, it is listed and not made (`InJob::Listed`). It
  stands in a job as a bound change does in every other way.
- **FR-002**: In a job's run, a listed change that would ask is
  appended to the run's list: checked (its arguments and its own
  check), audited once, never run. The agent is answered with a fixed
  line and the count of rows. A standing rule's refusal still refuses
  and its allowance still makes the change.
- **FR-003**: A row is the change's feature, action, arguments and
  digest. The same call listed again in a run is one row. A list holds
  at most `list_max` rows.
- **FR-004**: When a job's run that listed rows ends, the core reads
  each row's "before" with the action's listing (`Listing::before`), keeps it with
  the row, makes one ask for the list, enters it in the run's record
  as the step's call, and the run ends waiting on it.
- **FR-005**: A list's card is the core's: who asks, the job, a count,
  and every row with a tick, what it is about now and its fields as the
  action's prompt names them, all outside text escaped; a yes and a no.
  No standing rule is offered.
- **FR-006**: On the person's yes, with the rows they left ticked, the
  core makes each ticked row in order as the agent that listed it,
  through the kernel's checks; skips a row whose "before" differs now;
  keeps each row's outcome; and settles the list's entry in the
  sitting's record `done` when at least one was made, with a count as
  its held text.
- **FR-007**: A change made from a list is found by the job's guard
  against a change made twice.
- **FR-008**: A script in a job's run may make up to `job_max_calls`
  calls within `job_deadline_secs`; elsewhere `max_calls` within
  `deadline_secs`.
- **FR-009**: A list's rows are deleted `keep` days after it ends.
- **FR-010**: `google_contacts.add` and `google_contacts.change` are
  listed in a job.
- **FR-011**: `job_start`'s words say that a change to many things is
  a job whose changes are put to the person as one list.

### Key Entities

- **List row** (`list_rows`, a core table under the owner policy):
  owner, the list's ask, the run, the job, its place, the feature and
  action, the arguments, the digest, the "before", its state (listed,
  made, skipped, failed, refused, unticked) and when it ended.

## Success Criteria

- **SC-001**: A job of 240 contact changes asks the person once, and
  the person sees every change before any is made.
- **SC-002**: Every check in `make check` and CI passes, the
  conformance walk untouched.

## Out of scope (named, for the owner to decide later)

- Lists in a chat (after a few changes, the rest become a job's list).
- Undoing a list.
- A recipe saving its scripts.
- The gate counting a result's items to suggest a job.
- Effective planning: how a job's plan handles near matches (the
  owner's note of 2026-12-19, a topic of its own).
