# Feature Specification: sesh knows what it did

**Feature Branch**: `claude/project-thread-tpa8mp`

**Created**: 2026-12-21

**Status**: Draft

**Input**: The owner, 2026-12-21, "Start phase 3" of the fixes from the
architectural reviews of main at b382f46 (Claude's and Astra's, in the
owner's channel). Phase 3 was described as: prove what actually
happened, with a durable record of every change made outside sesh,
evidence that a job's step finished, and a principle in the
constitution. Astra's principle: "Sesh must be able to explain what it
intends to do, establish what it actually did, and safely recover from
anything in between." The owner: "please remember to always use
speckit".

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A change made outside is never forgotten (Priority: P1)

RJ's agent sends an email for him. Gmail takes it, and then the gateway
restarts (or its database fails) before sesh writes down that it was
sent. Today nothing durable says a send was under way: the run is ended
as interrupted and the send is simply gone from sesh's memory. With this
change sesh wrote down that it was about to send before it called
Gmail, so after the restart it knows the outcome is unknown and says so.

**Why this priority**: a change made twice, or a change made and then
denied, is the worst thing an assistant that acts for a person can do.

**Independent Test**: record an operation as started, restart (recover)
without finishing it, and see it become unknown and the agent told.

**Acceptance Scenarios**:

1. **Given** a change of a feature that reaches outside sesh, **When**
   it runs, **Then** a record of it (who, which run, which feature and
   action, a digest of the call, never its content) is kept before the
   outside call, and once it ends the record says done, failed or
   unknown.
2. **Given** a change whose record says started when the gateway
   starts, **When** the gateway recovers, **Then** the record says
   unknown and the agent that made it is told, in the gateway's words,
   that whether it was made is unknown and to check before trying
   again.
3. **Given** a change whose database commit failed after the outside
   call, **When** the call ends, **Then** its record says unknown.
4. **Given** a change of a feature that reaches nothing outside sesh
   (memory, files, a job's own rows), **When** it runs, **Then** no
   record is kept: its rows commit or roll back with the change.

---

### User Story 2 - An unknown change isn't made again blindly (Priority: P1)

The send's outcome is unknown. On its next turn the agent tries the same
send again. Today nothing stops it. With this change the gateway refuses
the same call for a while and tells the agent to look first, for
example in the sent folder.

**Why this priority**: the unknown state is worth recording only if it
stops the repeat that would make the change twice.

**Independent Test**: leave an unknown record for a call, make the same
call as the agent, and see it refused with the check-first words; make
it as the person or after the hold, and see it run.

**Acceptance Scenarios**:

1. **Given** an unknown record for a call, **When** the agent makes the
   same call (same feature, action and arguments) within the hold,
   **Then** it is refused, audited, and nobody is asked.
2. **Given** the same, **When** the person (on a card) or the operator
   makes it, **Then** it runs: they have looked.
3. **Given** an unknown record older than the hold, **When** the agent
   makes the same call, **Then** it runs as any call does.
4. **Given** an unknown record for a call, **When** the agent makes a
   different call, **Then** it is not held.

---

### User Story 3 - What a provider made is named (Priority: P2)

When Gmail sends a message it answers with the message's id; when
Calendar adds an event, with the event's id. Today that id is only in
the tool's result text. With this change the gateway keeps it beside
the change, as the provider's evidence that the change was made.

**Why this priority**: it is what lets sesh, later, say what it made and
find it again; on its own it changes nothing a person sees.

**Independent Test**: make a change whose provider answers with an id
and see the id kept on its record and on the run's record.

**Acceptance Scenarios**:

1. **Given** a change whose provider answers with the id of what was
   made or changed (a sent or drafted message, an added or changed
   event, an added or changed contact, a created document, a filed
   document), **When** it ends done, **Then** that id is kept on its
   record and on the run's entry for it.
2. **Given** a change whose provider gives no id, **When** it ends done,
   **Then** nothing is invented.

---

### User Story 4 - A browser step isn't done until the agent looked (Priority: P1)

A job's step is "submit the form". The agent's submit is a click on the
page; the page answers "payment declined". Today the step is proven
because the click succeeded. With this change a step whose tool's reply
doesn't itself show the change took effect is proven only when the agent
also looked at the result in that step, and otherwise it runs again with
words asking the agent to check what happened.

**Why this priority**: tool success is not the outcome; this is Astra's
second finding and the one that matters for any errand done on a page.

**Independent Test**: a job whose do step's tool doesn't confirm; the
sitting makes the change and replies, with and without a read after it.

**Acceptance Scenarios**:

1. **Given** a `do` step whose tool's reply doesn't show the change
   took effect, **When** its sitting made the change and then read
   something new, **Then** the step is proven.
2. **Given** the same, **When** the sitting made the change and read
   nothing after it, **Then** the step is not proven, it is not counted
   as made, and the next sitting is told to look at the result before
   saying it is done.
3. **Given** a `do` step whose tool's reply shows the change took effect
   (a provider's answer), **When** its sitting made the change, **Then**
   the step is proven as today.

---

### User Story 5 - The principle is written down and checked (Priority: P2)

The constitution says what sesh must be able to do about its own
actions, and names the checks that hold it to that.

**Why this priority**: a guarantee with no check decays (principle X).

**Independent Test**: the constitution holds the principle at its new
version, and the tests it names exist.

**Acceptance Scenarios**:

1. **Given** the constitution, **When** read, **Then** it holds a
   principle that sesh records what it intends before it acts outside,
   establishes what it did, and recovers safely from anything in
   between, at a MINOR version bump, with its checks named.

---

### User Story 6 - A payment page's outcome is noted (Priority: P1)

RJ's job pays for an order through a shop's checkout in the browser.
After the submit, the page says "Thank you for your order, order number
A-10492" or "Your card was declined". The owner (2026-12-21): "When
submitting payment forms, the agent should look for order numbers,
payment success mentions etc". With this change the gateway reads the
page a browser change lands on for an order, confirmation or reference
number and for wording that says a payment or order went through or
failed, and keeps what it finds as that change's evidence; and a job's
`do` step tells the agent to say, in its reply, what shows the change
was made.

**Why this priority**: a payment's outcome is the one thing an errand
on a page must not get wrong.

**Independent Test**: a confirmation page and a declined page, read by
the gateway's evidence reader; a do step's page.

**Acceptance Scenarios**:

1. **Given** a browser change that lands on a page naming an order,
   confirmation, booking or reference number, **When** it ends done,
   **Then** that number, the page's site and title are kept as its
   evidence.
2. **Given** a page with wording that a payment or order went through
   ("payment successful", "order confirmed", "thank you for your
   order"), or that it failed ("declined", "payment failed"), **When**
   the change ends, **Then** the evidence says so in the gateway's own
   words (went through, failed), never the page's.
3. **Given** a page with neither, **When** the change ends, **Then** the
   evidence is the page's site and title only.
4. **Given** a job's `do` step, **When** its sitting runs, **Then** the
   step's page tells the agent to say what shows the change was made:
   an order or confirmation number, or whether a payment went through,
   and to download a receipt the page offers (the owner: "If printing
   receipts is offered, this would be the best verification"); a
   receipt downloaded is kept as a file, and the evidence says so.

---

### Edge Cases

- A change that asks the person first: its record starts only when the
  approved call runs, not when it is asked.
- A change that needs a grant, or that a service asks the person to
  confirm: nothing was made outside; its record says failed (the call
  ended without a change), never unknown.
- A change refused by the provider (`Refusal::Outside`): failed.
- The database is down when the record would be written: the change
  does not run, as any change does not run without its audit row.
- A listed change in a job (specs/100) is made later, one row at a
  time, when the person approves the list; each row's call is a change
  like any other and gets its record then.
- The same unknown call held, then the person approves it on a card:
  it runs.
- An unknown record is never shown with the call's content: only its
  feature, action and digest are kept.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Before a change of a feature that reaches outside sesh
  runs (any actor), the gateway MUST keep a record of it, committed on
  its own: owner, actor's agent and run if any, feature, action, a
  digest of the call's arguments, state started, and the time. It MUST
  NOT keep the call's content.
- **FR-002**: When the change ends, the record MUST say done (the change
  committed), failed (the handler refused or failed, or the person was
  asked to connect or confirm), or unknown (the commit failed after the
  handler returned).
- **FR-003**: At start-up the gateway MUST turn every record still
  started into unknown, and tell the agent that made it, in a notice in
  the gateway's own words naming the feature and action, that whether
  it was made is unknown and to check before trying again.
- **FR-004**: An agent's change MUST be refused, audited and asked of
  nobody when a record with the same owner, feature, action and digest
  is unknown and younger than the hold (a setting, default one day). A
  person's and the operator's calls MUST NOT be held.
- **FR-005**: A change's outcome MUST be able to carry the provider's
  own id of what it made or changed; where it does, the gateway MUST
  keep that id, bounded, on the change's record and on the run's entry.
  Gmail's draft and send, Calendar's add and change, Contacts' add and
  change, Docs' create and Paperless's upload MUST carry it.
- **FR-006**: A job's `do` step whose tool doesn't confirm (its reply
  doesn't show the change took effect) MUST be proven only when the
  step's sitting made the change and then a read that brought something
  new; otherwise the step MUST NOT be proven, and the next sitting MUST
  be told to look at the result first. A step whose tool confirms MUST
  be proven as today.
- **FR-007**: The constitution MUST hold the principle, at a MINOR bump,
  naming its checks.
- **FR-008**: The records MUST be kept no longer than the run records
  are (`runs_keep_days`), and MUST be under the owner's row-level
  security like every other owner's row.
- **FR-009**: A browser change's evidence MUST be read by the gateway
  from the page it landed on: an order, confirmation, booking or
  reference number if the page names one; "went through" or "failed"
  in the gateway's words where the page has wording from a fixed list;
  and the page's site and title; bounded, as any evidence is.
- **FR-010**: A job's `do` step's page MUST tell the agent to say, in
  its reply, what shows the change was made: an order or confirmation
  number, or whether a payment went through.

### Key Entities

- **Operation**: one change made outside sesh: owner, agent, run,
  feature, action, digest, state (started, done, failed, unknown), the
  provider's id if any, started and ended times.
- **Evidence**: the provider's id on an operation and on the run's
  entry for it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: No change that reaches outside can end with sesh holding
  no record of it: every such change has a record before its outside
  call (a test fails the commit and restarts, and finds unknown).
- **SC-002**: After a restart, the agent that made an interrupted
  change is told on its next turn, every time.
- **SC-003**: The same call cannot be made twice by an agent while its
  first outcome is unknown, within the hold.
- **SC-004**: A browser-made job step whose result nobody looked at is
  never shown as done.
- **SC-005**: Every check the new principle names runs in CI.

## Assumptions

- The audit log stays write-only to the gateway; the record is a table
  of its own, the gateway can read it.
- "Reaches outside" is the same test phase 1 uses (a feature with
  outside services, credentials or a session).
- A digest of the arguments is enough to know "the same call"; the run
  record already keeps one (`runs::digest`).
- Reconciling with the provider (asking Gmail whether the message was
  sent) is not done by the core: the agent is told to look, and it can,
  with the feature's own reads.
- No payments exist yet; the record is in place before any do.

## Clarifications

### Session 2026-12-21

Asked and answered in the owner's absence, from the review's text and
the repo's rules; the owner can overturn any in review.

- Q: How long is an identical call held after an unknown outcome? →
  A: One day by default, a setting (`unknown_hold_secs`); the person
  and the operator are never held, so there is always a way past it.
- Q: What counts as "looked at the result" for a browser step? → A: a
  read in the same sitting, after the change, that brought something
  new, as a `find` step's proof counts it. The gate does not judge
  what the page says; the agent does, and its reply is the step's
  note.
- Q: Is the provider's id shown to the person? → A: Not in this phase;
  it is kept for sesh. Showing it is a card change for later.
- Q: Should the core ask the provider whether an unknown change was
  made (reconcile)? → A: Not in this phase: no provider offers that in
  one shape, and the agent already has the feature's reads.

### Session 2026-12-21 (evening)

- The owner: "Would agents make note of site confirmation screens?",
  then "When submitting payment forms, the agent should look for order
  numbers, payment success mentions etc". → US6, FR-009, FR-010.
- Q: Does "failed" wording stop the step being proven? → A: No: a
  success page can mention failure ("if your payment failed, call
  us"), so the gateway notes it and the agent judges; the evidence and
  the agent's note say which.
- Q: In which languages is the wording read? → A: English, from a fixed
  list in the browser feature; a page in another language gives its
  site, title and any number only.
- The owner: "If printing receipts is offered, this would be the best
  verification". → A receipt offered as a download is downloaded and
  kept (US6 scenario 4). A print button opens the browser's print
  dialog, which sesh's browser can't use; saving a page as a PDF is a
  new browser tool, asked of the owner as a follow-up (the tool list
  is within about 370 bytes of its bound).
