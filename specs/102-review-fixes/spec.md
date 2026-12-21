# Feature Specification: Fixes from the architectural reviews

**Feature Branch**: `claude/project-thread-tpa8mp`
**Created**: 2026-12-21
**Status**: Draft
**ADR**: 0099
**Input**: Two architectural reviews of main at b382f46 (2026-12-19),
one by Claude in the owner's channel and one by Astra, which the owner
pasted there. The owner chose "Start phase 1" on 2026-12-21: the small
fixes to what is already merged, in one pull request; then "Run
speckit" on this spec.

## Why

Five things on main don't do what their spec or ADR says, or say more
than the gateway knows:

1. A script in a job's run stops after the sitting's ten calls, so a
   job's step can't make the 500 calls specs/100 FR-008 and ADR 0098 d6
   give it. A script's own calls each take a place in the sitting
   (`core/agents/observe.rs`, `reserve`), and the list tests call the
   kernel directly, so nothing caught it.
2. When a change's handler ran and the commit then failed, the caller is
   told "the database failed; nothing was changed". For a feature that
   reaches an outside service the change may already be made there (a
   mail sent, an event added), and the run's record keeps nothing of it,
   so the guard against making a change twice (L-RUN-027) can't see it.
3. Deferred work marked running is made due again only when the
   gateway starts (`recover_deferred`). A handler that panics, or a
   write that fails after it, leaves the item running, and holding one
   of its kind's places (`at_most`), until the next restart.
4. An Open WebUI upgrade can merge itself: Dependabot groups it with the
   other services as a minor bump (0.14 to 0.15), and the merge bot
   merges what CI passed. Nothing ties `webui/switches.txt`, read from
   one Open WebUI version, to the version pinned in
   `deploy/compose.yaml`.
5. Some documents say what is no longer so.

## User Scenarios & Testing

### User Story 1 - A big job's script finishes its step (Priority: P1)

A person's job has a `do` step that lists 240 contact changes from one
script. The script makes all its calls, the list reaches the person's
card, and the step is proven.

**Why this priority**: specs/100 was built for this, and today it stops
at the tenth call.

**Independent Test**: one script in a job's run makes more calls than
the sitting allows, and each is made and recorded.

**Acceptance Scenarios**:

1. **Given** a job's run with a sitting of four calls, **When** a script
   makes six calls, **Then** all six are made, recorded, and none takes
   a place in the sitting.
2. **Given** a job's run whose sitting the model spent with its own
   calls, **When** a script starts, **Then** it is refused as before.
3. **Given** a chat's run with a sitting of four, **When** a script makes
   five calls, **Then** the fifth is refused (unchanged).

---

### User Story 2 - The person is told when sesh can't know (Priority: P1)

An agent sends a mail for the person; the mail goes out, and the
gateway's database fails as the action commits. The person is told the
outcome is unknown and to check, not that nothing changed.

**Why this priority**: a wrong "nothing was changed" can lead to a mail
sent twice.

**Independent Test**: a commit made to fail after a change's handler
returned.

**Acceptance Scenarios**:

1. **Given** a feature that declares an outside service, **When** its
   change's commit fails after the handler returned, **Then** the
   caller gets the unknown-outcome words, the audit row says unknown,
   and the run's record keeps the call as `unknown`.
2. **Given** an approved change, **When** its commit fails the same way,
   **Then** the ask settles as `unknown`.
3. **Given** a feature that reaches nothing outside, **When** its commit
   fails, **Then** the caller is told nothing was changed (unchanged).

---

### User Story 3 - Background work recovers without a restart (Priority: P2)

A file's embedding handler dies mid-run. Within the lease the item is
picked up again, and the embedding kind's one place is free.

**Independent Test**: an item marked running long ago is run at the
next pass; a handler slower than the lease is stopped.

**Acceptance Scenarios**:

1. **Given** an item running since before its lease, **When** the next
   pass runs, **Then** the item runs, without a restart.
2. **Given** an item running within its lease, **When** a pass runs,
   **Then** it is left alone.
3. **Given** a handler slower than its lease, **When** it runs, **Then**
   it is stopped, rolled back, and the item waits for its next try.

---

### User Story 4 - An Open WebUI upgrade waits for a person (Priority: P2)

Dependabot proposes a new Open WebUI. The pull request fails CI until
the operator has read its switches again, so it never merges by itself.

**Independent Test**: the version `webui/switches.txt` names differs
from the pinned image, and a test fails.

**Acceptance Scenarios**:

1. **Given** the pinned Open WebUI and the switch list's version agree,
   **Then** the test passes.
2. **Given** a bump of the image alone, **Then** the test fails and says
   what to read again.

### Edge Cases

- A script's call after the job's sitting was closed by a repeat: refused,
  as any call in a closed sitting.
- A failed commit on a read: reads change nothing, so the words stay
  "nothing was changed".
- A deferred item claimed before this change (no `claimed_at`): it never
  times out by lease; the start's recovery still makes it due. sesh is
  built as if fresh (ADR 0043 d30), so none exists.
- An item added again while it runs past its lease: the lease puts it
  back to waiting with its tries as they are.

## Clarifications

### Session 2026-12-21

Choices made where the reviews or earlier specs left a question open.
Each is listed in the pull request as the owner's to change.

- Q: Do a script's calls count against the sitting outside a job? → A:
  Yes, as specs/093 FR-003 says; only a job's script has its own budget
  (specs/100 FR-008).
- Q: How is "reaches outside" known? → A: From the feature's declaration
  (an outside service, a credential or a session), not from the handles
  the handler used: never wrong in the unsafe direction.
- Q: Should the guard against making a change twice treat `unknown` as
  made? → A: Not here; that is the operation record's spec.
- Q: How long is the lease? → A: 30 minutes (`deferred_lease_secs`),
  longer than any deferred handler is known to take.
- Q: Should merged ADRs be marked Accepted? → A: No. Which are Accepted
  is the owner's word; 45 say Proposed.

## Requirements

- **FR-001** In a job's run, a call a script makes (`/call`) takes no
  place in the sitting: it is recorded, labelled and answered with the
  gate's lines as today, its arguments, kernel, asks and audit are as
  today, and the script's own budget (`job_max_calls`,
  `job_deadline_secs`) bounds it. Once the sitting's calls are closed,
  a script's call is refused as today.
- **FR-002** In a chat's or a schedule's run, a script's call takes its
  place in the sitting as today (specs/093 FR-003).
- **FR-003** When a change's handler returned and the commit failed,
  and the change's feature reaches outside the gateway (it declares an
  outside service, a credential, or a session), the caller is told the
  outcome is unknown and to check before trying again; the audit row
  says so, and the run's record keeps the call as `unknown`. A change of
  a feature that reaches nothing outside keeps "the database failed;
  nothing was changed", which is true: its transaction rolled back.
- **FR-004** A stored call (an approved ask) whose commit failed in the
  same way settles as `unknown`, not `failed`.
- **FR-005** A deferred item is claimed with the time of its claim. An
  item running longer than `deferred_lease_secs` (default 1800) is due
  again at the next pass, without a restart, and its handler is given
  no longer than the lease to finish; a handler that runs past it is
  stopped, rolled back and tried again as a failed try.
- **FR-006** Dependabot opens Open WebUI's bump as a pull request of its
  own, apart from the other services' group, and a test fails while the
  version `webui/switches.txt` was read from differs from the one
  `deploy/compose.yaml` pins. So an Open WebUI bump can't pass CI, and
  the merge bot never merges it, until a person has read its switches
  again.
- **FR-007** The documents: ADR 0098 is in the ADR index; ADR 0030
  and ADR 0043 list ADR 0089 among the ADRs that amend them; the
  solutions architecture keeps the audit log 365 days, as the code
  does; AGENTS.md lists every handle a feature gets. Which ADRs are
  Accepted stays the owner's word: the 45 marked Proposed, 0089, 0097
  and 0098 among them, are left as they are.

## Out of scope

The rest of the reviews' fixes: a scheduler pass per agent, a smaller
prompt for a small model, proof of a change's outcome, keeping a
transaction open while a handler waits on the outside, a record of each
outside operation with reconciliation, install profiles. Each is its own
spec.

## Success criteria

- **SC-001** A script in a job's run makes more than ten calls in one
  execution, each made and recorded, with a sitting of ten.
- **SC-002** Each acceptance scenario has a test; the new tests fail on
  main and pass with the change.
- **SC-003** `make check` and every CI stack group pass.
